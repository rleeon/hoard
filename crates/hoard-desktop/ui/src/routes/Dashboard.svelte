<script lang="ts">
  /**
   * Dashboard, live view of every tracked save (1.1.0 redesign).
   *
   * A cover grid (one SaveGameCard per save) instead of the old list rows,
   * plus a summary bar with library-wide totals. Hydrates from
   * `list_tracked_saves`; live status pills are driven by the agent activity
   * store (subscribed at boot). Stored-version counts are fetched lazily per
   * card (`list_save_snapshots`) and refetched when the live session confirms
   * a new version for that save.
   *
   * The panel distinguishes the version THIS device holds from the cloud
   * head (local_version_num vs cloud_version_num, ADR 0021 D.10): the pill
   * is local, the cover chip is cloud. That split lives in SaveGameCard.
   */
  import { onDestroy, onMount, untrack } from "svelte";
  import { push } from "svelte-spa-router";
  import {
    AlertTriangle,
    Clock,
    Cloud,
    Gamepad2,
    HardDrive,
    Layers,
    Pin,
    Plus,
    RefreshCw,
    Trash2,
  } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import Button from "../lib/components/Button.svelte";
  import Card from "../lib/components/Card.svelte";
  import GridPager from "../lib/components/GridPager.svelte";
  import Input from "../lib/components/Input.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import SaveGameCard from "../lib/components/SaveGameCard.svelte";
  import ShelfHeader from "../lib/components/ShelfHeader.svelte";
  import ShelfTile from "../lib/components/ShelfTile.svelte";
  import WarningsTray from "../lib/components/WarningsTray.svelte";
  import * as api from "../lib/api";
  import type {
    EngineDownReason,
    KeyringFault,
    MirrorWarning,
    LinkWarning,
    FolderWarning,
    LearnWarning,
    MissingFolder,
    TrackedSave,
  } from "../lib/api";
  import { auth, refreshQuota } from "../lib/stores/auth";
  import { signOutEverything } from "../lib/stores/session";
  import { storageGamesCloud } from "../lib/stores/cloud";
  import { comparePinned, pinPosition } from "../lib/stores/pins.svelte";
  import Select from "../lib/components/Select.svelte";
  import { activity, status } from "../lib/stores/agent";
  import {
    customNames,
    automaticName,
    gameName,
    hydrateGameNames,
    rememberShelves,
    setGameName,
  } from "../lib/stores/gameNames";
  import {
    cardWidth,
    fitCardWidth,
    fitDashboardWidth,
  } from "../lib/stores/cardSizes.svelte";
  import {
    coverAspect,
    hydrateCoverAspect,
  } from "../lib/stores/coverAspect.svelte";
  import { toastError, toastSuccess } from "../lib/stores/toasts";
  import { perfCount, perfIsOff } from "../lib/stores/perf";
  import {
    keepPage,
    keepShelf,
    keptPage,
    keptShelf,
    pageCount,
  } from "../lib/stores/gridPages";
  import {
    formatBytes,
    fmtDateTime,
    fmtRelativeTime,
  } from "../lib/utils/format";
  import { settleOn, shelfKey, shelve, type Row } from "../lib/utils/shelves";

  let saves = $state<TrackedSave[]>([]);
  $effect(() => rememberShelves(saves));
  let loading = $state(true);
  let signingOut = $state(false);
  let now = $state(Date.now());

  // Panel ordering. "recent" (default) = newest last backup first;
  // "size" = biggest cloud footprint first. Every size in this view is the
  // SERVER-side one (`total_size_bytes`), the panel never shows local sizes,
  // that's the Library's job.
  let sortBy = $state<"recent" | "size">("recent");

  // Card size for this screen, until the corner is dragged. Refitted when the
  // grid's width or the visible height changes, not on every resize the grid
  // reports: its own height moves with the size it is given, and the details'
  // height with the width, which would chase each other.
  let grid = $state<HTMLDivElement | null>(null);
  $effect(() => {
    const el = grid;
    if (!el) return;
    const aspect = coverAspect();
    const scroller = el.closest("main") ?? document.documentElement;
    let last = "";
    const refit = () => {
      perfCount("refit");
      if (perfIsOff("refit")) return;
      const key = `${el.clientWidth}x${scroller.clientHeight}`;
      if (key === last) return;
      last = key;
      const card = el.querySelector<HTMLElement>("[data-card]");
      const cover = card?.querySelector<HTMLElement>("[data-cover]");
      const info = card && cover ? card.offsetHeight - cover.offsetHeight : 150;
      const gap = parseFloat(getComputedStyle(el).columnGap) || 20;
      fitCardWidth(
        "dashboard",
        fitDashboardWidth(el.clientWidth, scroller.clientHeight, aspect, info, gap),
      );
    };
    refit();
    const observer = new ResizeObserver(refit);
    observer.observe(el);
    observer.observe(scroller);
    return () => observer.disconnect();
  });

  const sortedSaves = $derived.by(() => {
    const arr = [...saves];
    if (sortBy === "size") {
      // Rank by the real cloud footprint when we have it: "biggest" has to
      // mean "what's eating the quota", which is the whole point of sorting
      // by size. Falls back to the head size before the footprints land.
      const weight = (s: TrackedSave) =>
        footprints[s.save_id] ?? s.total_size_bytes ?? 0;
      arr.sort((a, b) => weight(b) - weight(a));
    } else {
      const t = (s: TrackedSave) =>
        s.last_backup_at ? new Date(s.last_backup_at).getTime() : 0;
      arr.sort((a, b) => t(b) - t(a));
    }
    // Pinned games lead whatever the order chosen. The sort is stable, so the
    // rest keep it.
    arr.sort((a, b) => comparePinned(a.game_slug, b.game_slug));
    return arr;
  });

  // ---- shelves
  // An emulator's games are one tile that opens onto their cards
  // (`utils/shelves.ts`): a RetroArch folder brings hundreds. It stands where the
  // first of them would, so the one played last keeps it at the front.
  let openShelfId = $state(keptShelf("dashboard"));
  const shelfSaves = $derived(
    openShelfId === null ? [] : sortedSaves.filter((s) => s.shelf?.id === openShelfId),
  );
  // Nothing left on it (all deleted): back to every game.
  const openShelf = $derived(shelfSaves[0]?.shelf ?? null);

  const rows = $derived.by((): Row<TrackedSave>[] =>
    openShelf
      ? shelfSaves.map((item) => ({ kind: "item", item }))
      : shelve(
          sortedSaves,
          (s) => ({ slug: s.game_slug, shelf: s.shelf }),
          (slug) => pinPosition(slug) > 0,
        ),
  );

  function goShelf(id: string | null) {
    const from = openShelfId;
    openShelfId = id;
    keepShelf("dashboard", id);
    void settleOn(
      id === null && from !== null
        ? `[data-nav-key="${CSS.escape(shelfKey(from))}"]`
        : "[data-nav-back]",
    );
  }

  // ---- pages
  // 36 tiles: the pager and 35 games. 36 fills every row at 2, 3, 4 and 6
  // columns, and the card size moves the count. Only the page on screen is
  // mounted, covers and version counts included.
  const PAGE_SIZE = 35;
  // An open shelf has pages of its own, and leaves the games on the one they were.
  const pageGrid = $derived(openShelf ? shelfKey(openShelf.id) : "dashboard");
  let page = $derived(keptPage(pageGrid, sortBy));
  const pages = $derived(pageCount(rows.length, PAGE_SIZE));
  // A delete can take the last page away from under it.
  const pageIndex = $derived(Math.min(page, pages - 1));
  const pageRows = $derived(
    rows.slice(pageIndex * PAGE_SIZE, (pageIndex + 1) * PAGE_SIZE),
  );
  const pageSaves = $derived(
    pageRows.flatMap((r) => (r.kind === "item" ? [r.item] : [])),
  );

  function goPage(n: number) {
    page = n;
    keepPage(pageGrid, sortBy, n);
  }

  // Slugs tracked more than once (two folders of the same game): the card
  // shows the label chip only for these, so single-save games stay clean.
  const dupSlugs = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const s of saves) {
      counts.set(s.game_slug, (counts.get(s.game_slug) ?? 0) + 1);
    }
    return new Set(
      [...counts].filter(([, n]) => n > 1).map(([slug]) => slug),
    );
  });

  // ---- version counts
  // Stored-version counts (per-card "Total versions" + summary bar).
  // Fetched lazily after the list lands, one read-only call per save, never
  // blocking the grid. Refetched when the live session confirms a new
  // version for that save (upload committed / auto-restore landed).
  //
  // All of them come in one request (`listVersionCounts`). Asking save by
  // save was 1000 requests for the 1000-game library, all at once; that is
  // still the way with a server that can't answer in one, four at a time and
  // the page on screen first. A new version refetches only its own save.
  let versionCounts = $state<Record<string, number | null>>({});
  let bulkCounts = $state<"pending" | "done" | "failed">("pending");
  const countsRequested = new Set<string>();
  // The live version each save had when first seen here; only a move from it
  // is a new version this panel has not counted.
  const seenLiveVersion = new Map<string, number | null>();
  const versionQueue = new Set<string>();
  const VERSION_FETCHES = 4;
  let versionsInFlight = 0;

  function queueVersions(saveId: string) {
    versionQueue.add(saveId);
    pumpVersions();
  }

  function pumpVersions() {
    // Untracked: called from the effect below, which would otherwise rerun
    // on every page turn.
    const onScreen = untrack(() => pageSaves);
    while (versionsInFlight < VERSION_FETCHES && versionQueue.size > 0) {
      const id =
        onScreen.find((s) => versionQueue.has(s.save_id))?.save_id ??
        versionQueue.values().next().value!;
      versionQueue.delete(id);
      versionsInFlight++;
      void fetchVersions(id).finally(() => {
        versionsInFlight--;
        pumpVersions();
      });
    }
  }

  onDestroy(() => versionQueue.clear());

  async function fetchVersions(saveId: string) {
    try {
      const snaps = await api.listSaveSnapshots(saveId, false);
      versionCounts = { ...versionCounts, [saveId]: snaps.length };
    } catch {
      // Unavailable (an offline server, a pruned save): the card shows a dash.
      versionCounts = { ...versionCounts, [saveId]: null };
    }
  }

  async function loadVersionCounts() {
    let counts: Record<string, number> | null = null;
    try {
      counts = await api.listVersionCounts();
    } catch {
      // The one request failed: the old way below still gets the numbers.
    }
    if (!counts) {
      if (bulkCounts === "pending") bulkCounts = "failed";
      else for (const s of saves) queueVersions(s.save_id);
      return;
    }
    const next = { ...versionCounts };
    for (const s of saves) {
      // Missing is a save the server doesn't have (never uploaded): a dash,
      // as its own listing failing gave.
      next[s.save_id] = counts[s.save_id] ?? null;
      countsRequested.add(s.save_id);
    }
    versionCounts = next;
    bulkCounts = "done";
  }

  $effect(() => {
    const ready = bulkCounts !== "pending";
    let anyChanged = false;
    for (const s of saves) {
      const live = $activity[s.save_id]?.last_version ?? null;
      const changed =
        seenLiveVersion.has(s.save_id) &&
        live != null &&
        seenLiveVersion.get(s.save_id) !== live;
      seenLiveVersion.set(s.save_id, live);
      if (changed) {
        countsRequested.delete(s.save_id);
        anyChanged = true;
      }
      if (ready && !countsRequested.has(s.save_id)) {
        countsRequested.add(s.save_id);
        queueVersions(s.save_id);
      }
    }
    // A committed version moves the footprint too. One call for the whole
    // batch, not one per save: the endpoint is account-wide.
    if (anyChanged) void fetchFootprints();
  });

  // ---- cloud footprint
  // Real cloud footprint, per save and account-wide.
  //
  // The manifest only carries each save's HEAD version (`total_size_bytes`),
  // so summing it answers "what would a restore pull down", never "what am I
  // storing", version history is forever, and a game whose folder is
  // rewritten wholesale each save can hold many times its head size. Showing
  // the head sum next to the sidebar's quota bar put two contradictory
  // totals on the same screen; a user with 34.9 MB of heads and 79 MB of
  // quota reasonably read it as a billing bug. The cards show this per save;
  // the summary moved to this machine's disk (see `localSize`).
  //
  // `/v1/cloud/storage/games` already computes the honest number (it drives
  // the "free up space" dialog): per save, its exclusive deduplicated blobs.
  // Cloud-only, self-hosted has no quota and no black box, so there we keep
  // falling back to the head sum.
  let footprints = $state<Record<string, number>>({});
  let footprintsLoaded = $state(false);

  // Backup-mirror warnings for saves already tracked (P9). Read from the scan
  // cache rather than triggering a scan: the tick refreshes it every 10 min
  // anyway, and the panel must not pay for a detection pass on mount.
  let mirrorWarnings = $state<MirrorWarning[]>([]);
  let linkWarnings = $state<LinkWarning[]>([]);
  let folderWarnings = $state<FolderWarning[]>([]);
  let learnWarnings = $state<LearnWarning[]>([]);
  let missingFolders = $state<MissingFolder[]>([]);

  async function loadMirrorWarnings() {
    try {
      const report = await api.cachedDetection();
      mirrorWarnings = report?.mirror_warnings ?? [];
      linkWarnings = report?.link_warnings ?? [];
      folderWarnings = report?.folder_warnings ?? [];
      learnWarnings = report?.learn_warnings ?? [];
      missingFolders = report?.missing_folders ?? [];
    } catch {
      // No cache yet (first run) or unreadable: nothing to warn about that we
      // can prove, so stay quiet rather than guess.
      mirrorWarnings = [];
      linkWarnings = [];
      folderWarnings = [];
      learnWarnings = [];
      missingFolders = [];
    }
  }

  // The footprint is the heaviest thing the server works out for an account
  // (15 s for one with 34 saves on 2026-11-26), and every committed version
  // asks for it again. One at a time, the asks that land meanwhile folded into
  // a single later one, and never two closer than this.
  const FOOTPRINTS_GAP_MS = 30_000;
  let footprintsBusy = false;
  let footprintsAgain = false;
  let footprintsAt = 0;
  let footprintsTimer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(footprintsTimer));

  async function fetchFootprints() {
    // Cloud only. Self-hosted (and signed out) settle straight into "asked and
    // there's nothing", so `undefined` keeps meaning "still loading" and the
    // cards don't sit on a spinner that will never resolve.
    if ($auth.user?.is_local_server !== false) {
      footprintsLoaded = true;
      return;
    }
    if (footprintsBusy || footprintsTimer) {
      footprintsAgain = true;
      return;
    }
    const wait = footprintsAt + FOOTPRINTS_GAP_MS - Date.now();
    if (wait > 0) {
      footprintsTimer = setTimeout(() => {
        footprintsTimer = undefined;
        void fetchFootprints();
      }, wait);
      return;
    }
    footprintsBusy = true;
    footprintsAgain = false;
    try {
      await loadFootprints();
    } finally {
      footprintsBusy = false;
      footprintsAt = Date.now();
      if (footprintsAgain) void fetchFootprints();
    }
  }

  async function loadFootprints() {
    try {
      const s = await storageGamesCloud();
      const next: Record<string, number> = {};
      for (const g of s.games) next[g.save_id] = g.freeable_bytes;
      // Blobs two live saves share belong to neither's exclusive footprint,
      // so the per-card figures fall short of the account total by exactly
      // this much. Kept aside rather than smeared across the cards.
      footprints = next;
      footprintsLoaded = true;
    } catch {
      // Offline / signed out: the cards fall back to their head size. No
      // error surfaced, this is a nicety on a view that must still render.
      footprintsLoaded = true;
    }
  }

  // The summary's size is this machine's disk, not the cloud. Any cloud
  // figure here sat next to the sidebar's and one of the two read as wrong:
  // after the 79 MB quota against 34.9 MB of heads, another user saw 70 MB in
  // the panel and nearly 2 GB in the cloud. The cloud total lives in the
  // sidebar under its cloud mark; what the save folders take on this disk
  // shows nowhere else. Orphan rows have no folder here and add nothing.
  const localSize = $derived(
    saves.reduce((sum, s) => sum + (s.local_size_bytes ?? 0), 0),
  );
  const totalVersions = $derived.by(() => {
    let sum = 0;
    let seen = false;
    for (const s of saves) {
      const c = versionCounts[s.save_id];
      if (typeof c === "number") {
        sum += c;
        seen = true;
      }
    }
    if (saves.length === 0) return "0";
    return seen ? String(sum) : "…";
  });
  function lastBackupOf(of: TrackedSave[]): string | null {
    let best: string | null = null;
    for (const s of of) {
      if (s.last_backup_at && (!best || s.last_backup_at > best)) {
        best = s.last_backup_at;
      }
    }
    return best;
  }
  const lastBackupAt = $derived(lastBackupOf(saves));

  // Per-user "max versions per save" cap. `null` = unlimited. Edited right
  // here in the panel (explicit user request: not in Settings). A numeric
  // input's bind:value yields `undefined` while empty/invalid, so normalise
  // through `?? null` everywhere.
  let maxVersions = $state<number | null>(null);
  let maxVersionsInput = $state<number | null>(null);
  let savingMaxVersions = $state(false);

  // The backups the user asks for by hand carry their own cap, unlimited by
  // default. With a shared cap, a save that autosaves every minute fills the
  // history in one session and takes out exactly the copy somebody made on purpose
  // before a boss.
  let maxManual = $state<number | null>(null);
  let maxManualInput = $state<number | null>(null);
  let savingMaxManual = $state(false);

  const maxVersionsDirty = $derived((maxVersionsInput ?? null) !== maxVersions);
  const maxManualDirty = $derived((maxManualInput ?? null) !== maxManual);

  // When applying a cap would delete versions, we stop and ask first. Set to
  // the pending {cap, count} while the confirmation modal is open.
  let confirmPrune = $state<{
    cap: number;
    count: number;
    manual: boolean;
  } | null>(null);

  async function applyMaxVersions(manual = false) {
    const next = (manual ? maxManualInput : maxVersionsInput) ?? null;
    if (next != null && (!Number.isInteger(next) || next < 1 || next > 10000)) {
      toastError($_("dashboard.max_versions_invalid"));
      return;
    }
    if (manual) savingMaxManual = true;
    else savingMaxVersions = true;
    try {
      if (next != null) {
        // Dry-run first: if this cap would prune stored versions, ask before
        // touching anything. Clearing the cap never prunes, no dialog.
        const count = await api.previewMaxVersions(next, manual);
        if (count > 0) {
          confirmPrune = { cap: next, count, manual };
          return;
        }
      }
      await commitMaxVersions(next, manual);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      savingMaxVersions = false;
      savingMaxManual = false;
    }
  }

  async function confirmPruneAndApply() {
    if (!confirmPrune) return;
    const { cap, manual } = confirmPrune;
    if (manual) savingMaxManual = true;
    else savingMaxVersions = true;
    try {
      await commitMaxVersions(cap, manual);
      confirmPrune = null;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      savingMaxVersions = false;
      savingMaxManual = false;
    }
  }

  async function commitMaxVersions(next: number | null, manual: boolean) {
    await api.setMaxVersions(next, manual);
    if (manual) maxManual = next;
    else maxVersions = next;
    toastSuccess($_("dashboard.max_versions_saved"));
    // Pruning frees server space right away, reflect it on the bar.
    refreshQuota().catch(() => {});
    // …and the stored-version counts this panel shows.
    void loadVersionCounts();
  }

  // ---- rename
  // Rename (display name). Purely presentational, per-device: it writes the
  // `gameNames` override store. The slug, the sync key, never changes.
  let renameTarget = $state<TrackedSave | null>(null);
  let renameDraft = $state("");
  let renaming = $state(false);

  function askRename(save: TrackedSave) {
    renameTarget = save;
    // Seed only with an existing override: an empty field means "revert to
    // the automatic name" (the placeholder shows what that is).
    renameDraft = $customNames[save.game_slug] ?? "";
  }

  async function confirmRename() {
    if (!renameTarget) return;
    const slug = renameTarget.game_slug;
    renaming = true;
    try {
      await setGameName(slug, renameDraft);
      toastSuccess($_("dashboard.rename_success"));
      renameTarget = null;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      renaming = false;
    }
  }

  // Tick once a second so "next backup in 28s" countdowns and relative times
  // animate. Skip the state write while the window is hidden (minimised / in
  // the tray): nobody can see them, and the write would force a pointless
  // re-render.
  //
  // Only a countdown needs every second. The relative times count in minutes,
  // so for them `now` moves only when a minute turns over for one of the saves:
  // writing it every second re-ran every card on the page to print the same text.
  function timesChanged(at: number, shown: number): boolean {
    if (saves.some((s) => $activity[s.save_id]?.state === "scheduled")) return true;
    return saves.some((s) => {
      if (!s.last_backup_at) return false;
      const then = Date.parse(s.last_backup_at);
      return Math.floor((at - then) / 60_000) !== Math.floor((shown - then) / 60_000);
    });
  }

  $effect(() => {
    const id = setInterval(() => {
      if (document.hidden || perfIsOff("tick")) return;
      const at = Date.now();
      if (timesChanged(at, now)) now = at;
    }, 1000);
    return () => clearInterval(id);
  });

  // Poll the storage quota every 30s while the dashboard is open. The panel
  // no longer renders its own QuotaBar (the sidebar's QuotaMini shows it),
  // but this poll is what keeps that sidebar figure fresh. Hidden window →
  // skip the round-trip; the next visible tick refreshes it.
  $effect(() => {
    const id = setInterval(() => {
      if (!document.hidden) refreshQuota().catch(() => {});
    }, 30_000);
    return () => clearInterval(id);
  });

  onMount(async () => {
    api
      .getMaxVersions()
      .then((n) => {
        maxVersions = n;
        maxVersionsInput = n;
      })
      .catch(() => {});
    api
      .getMaxVersions(true)
      .then((n) => {
        maxManual = n;
        maxManualInput = n;
      })
      .catch(() => {});
    void hydrateGameNames();
    void hydrateCoverAspect();
    try {
      saves = await api.listTrackedSaves();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      loading = false;
    }
    void loadVersionCounts();
    void fetchFootprints();
    void loadMirrorWarnings();
  });

  // A deliberate restart (a session handed over at sign-in, an update) reports
  // the engine stopped for a few milliseconds, and the banner said "the sync
  // service is stopped" over a service that was already back. It waits for the
  // stop to last.
  const engineDown = $derived(!loading && $status.known && !$status.running);
  let engineDownSettled = $state(false);
  $effect(() => {
    if (!engineDown) {
      engineDownSettled = false;
      return;
    }
    const t = setTimeout(() => (engineDownSettled = true), 3000);
    return () => clearTimeout(t);
  });

  /** Which sentence explains an engine that isn't up. An older service (or a
   *  failure we don't classify) reports nothing, and then the generic line is
   *  the honest answer, inventing a cause would be worse than "it's down". */
  function offlineMessageKey(
    reason: EngineDownReason | undefined,
    keyring: KeyringFault | null | undefined,
  ): string {
    switch (reason) {
      case "no_session":
        return "dashboard.service_offline_no_session";
      case "keyring_unreadable":
        return keyringMessageKey(keyring);
      case "session_expired":
        return "dashboard.service_offline_expired";
      case "unreachable":
        return "dashboard.service_offline_unreachable";
      default:
        return "dashboard.service_offline_banner";
    }
  }

  /** "The keyring won't hand it over" is one reason with four different next
   *  steps, and getting that wrong sends the user after the wrong thing: a
   *  machine with no secret-service daemon has nothing to unlock, and being told
   *  to unlock a login keyring there is a dead end. "Missing" is also a keyring
   *  that hasn't started yet: a service that lingers starts at boot, before the
   *  login that brings the keyring up, and the service retries when the app
   *  connects. Signing in again only helps when there is no keyring at all, so
   *  the sentence says both. An older service doesn't classify, and then the
   *  general sentence is what shows, exactly as before. */
  function keyringMessageKey(fault: KeyringFault | null | undefined): string {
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

  /** Signing in again is the actual fix for the session cases: it hands the
   *  service a session and, when the keyring is the problem, rewrites the item
   *  under the service so it can read it from then on. For anything else the
   *  button would be a placebo, so it isn't shown. */
  function fixableBySigningIn(reason: EngineDownReason | undefined): boolean {
    return (
      reason === "no_session" ||
      reason === "keyring_unreadable" ||
      reason === "session_expired"
    );
  }

  /** Closes both sessions, not just the self-hosted one. This button used to
   *  call `signOut()`, which meant a Cloud user got the engine stopped and a
   *  "signed out" toast while their Cloud session stayed on disk. */
  async function handleLogout() {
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

  async function backupNow(save: TrackedSave) {
    try {
      await api.backupNow(save.save_id);
      toastSuccess($_("dashboard.backup_queued"));
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  async function togglePause(save: TrackedSave) {
    const next = !save.paused;
    try {
      await api.setSavePaused(save.save_id, next);
      saves = saves.map((s) =>
        s.save_id === save.save_id ? { ...s, paused: next } : s,
      );
      toastSuccess(
        next ? $_("dashboard.paused_toast") : $_("dashboard.resumed_toast"),
      );
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  // ---- delete
  // Delete from the card. The other way to wipe a game from the server is
  // the bottom of the Library, which has to scan before it shows anything.
  //
  // "choose" asks where (this machine or the server) and only shows up when
  // there is something on both sides; a cloud-only row goes straight to
  // "confirm". Removing it from this machine is untrack: nothing is lost, so
  // it needs no second click. The server one does.
  //
  // Both close the dialog on the click and leave the card saying it's being
  // removed: the server delete takes ~5 s, and a dialog spinning that long
  // read as a hang. The row changes once the answer is in.
  let deleteTarget = $state<TrackedSave | null>(null);
  let deleteStep = $state<"choose" | "confirm">("choose");
  let removing = $state<Record<string, true>>({});

  // Ids already gone from the server. A list fetched before the delete landed
  // still carries them, and must not bring the card back.
  const deletedFromServer = new Set<string>();
  let reloadSeq = 0;

  const isCloudOnly = (s: TrackedSave) => s.orphan || !s.local_path;
  const isOnServer = (s: TrackedSave) =>
    s.cloud_version_num != null || s.total_size_bytes > 0;

  function nameOf(s: TrackedSave): string {
    return $gameName(s.game_slug);
  }

  function askDelete(save: TrackedSave) {
    deleteTarget = save;
    deleteStep = isCloudOnly(save) ? "confirm" : "choose";
  }

  function setRemoving(saveId: string, on: boolean) {
    const next = { ...removing };
    if (on) next[saveId] = true;
    else delete next[saveId];
    removing = next;
  }

  /** Only the newest list wins: two deletes in a row fire two reloads, and the
   *  older one answering last would undo the newer. */
  async function reloadSaves() {
    const seq = ++reloadSeq;
    try {
      const fresh = await api.listTrackedSaves();
      if (seq !== reloadSeq) return;
      saves = fresh.filter((s) => !deletedFromServer.has(s.save_id));
    } catch {
      // The card already changed locally; the next visit corrects the rest.
    }
  }

  async function deleteFromMachine() {
    if (!deleteTarget) return;
    const target = deleteTarget;
    deleteTarget = null;
    setRemoving(target.save_id, true);
    try {
      await api.untrackSave(target.save_id);
      // What the server holds stays, and the list shows it as a cloud-only
      // row from now on. Turned into one here so the card doesn't vanish and
      // come back when the reload lands.
      saves = isOnServer(target)
        ? saves.map((s) =>
            s.save_id === target.save_id
              ? {
                  ...s,
                  orphan: true,
                  local_path: "",
                  local_version_num: null,
                  local_size_bytes: null,
                  paused: false,
                }
              : s,
          )
        : saves.filter((s) => s.save_id !== target.save_id);
      toastSuccess(
        $_("library.untracked_toast", { values: { name: nameOf(target) } }),
      );
      void reloadSaves();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      setRemoving(target.save_id, false);
    }
  }

  async function deleteFromServer() {
    if (!deleteTarget) return;
    const target = deleteTarget;
    deleteTarget = null;
    setRemoving(target.save_id, true);
    try {
      await api.deleteSaveCompletely(target.save_id);
      deletedFromServer.add(target.save_id);
      saves = saves.filter((s) => s.save_id !== target.save_id);
      toastSuccess(
        $_("library.deleted_toast", { values: { name: nameOf(target) } }),
      );
      void reloadSaves();
      void fetchFootprints();
      refreshQuota().catch(() => {});
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      setRemoving(target.save_id, false);
    }
  }
</script>

<!-- In layers for the arrows (`spatialNav.ts`): the bar above the games, and
     the games, each game a layer of its own inside them. -->
<div data-nav-page class="mx-auto max-w-[1600px] px-8 py-8">
  <header class="mb-6">
    <h1
      class="font-display text-[28px] leading-tight font-semibold tracking-[-0.02em] text-zinc-50"
    >
      {$_("dashboard.title")}
    </h1>
  </header>

  <!-- Sync service down — and, since 1.1.1, *why*. The service reports a typed
       reason (`AgentStatus.reason`); this banner says it and offers the one
       action that fixes the session cases. The generic line stays as the
       fallback for an older service or an unclassified failure. -->
  <!-- Above the offline banner on purpose: the service being down is a
       transient the user already knows about, while syncing the wrong folder
       has been quietly costing them quota for weeks. -->
  {#if !loading && mirrorWarnings.length + linkWarnings.length + folderWarnings.length + learnWarnings.length + missingFolders.length > 0}
    <WarningsTray
      mirror={mirrorWarnings}
      links={linkWarnings}
      folders={folderWarnings}
      learn={learnWarnings}
      missing={missingFolders}
      {footprints}
      onMirrorFixed={async () => {
        saves = await api.listTrackedSaves();
        await loadMirrorWarnings();
        void fetchFootprints();
        void refreshQuota();
      }}
      onFolderFixed={async () => {
        saves = await api.listTrackedSaves();
        await loadMirrorWarnings();
      }}
    />
  {/if}

  <!-- `known` and not just `!running`: the store starts blank, and a banner
       that reads the blank paints "the service is stopped" over an app that is
       still opening — which is how a service with thirteen hours of uptime got
       reported as down. -->
  {#if engineDownSettled}
    <div
      class="mb-5 flex items-start gap-2.5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-sm text-amber-200"
    >
      <AlertTriangle size={15} class="mt-0.5 shrink-0 text-amber-400" />
      <div class="min-w-0 flex-1">
        <p>{$_(offlineMessageKey($status.reason, $status.keyring))}</p>
        <!-- El texto crudo del servicio. No es para el usuario medio, es para
             que pueda pegarlo en un reporte sin tener que encontrar el log. -->
        {#if $status.last_error}
          <p class="mt-1 break-words font-mono text-[11px] text-amber-200/60">
            {$status.last_error}
          </p>
        {/if}
      </div>
      {#if fixableBySigningIn($status.reason)}
        <Button variant="ghost" onclick={handleLogout} loading={signingOut}>
          {$_("dashboard.service_offline_signin")}
        </Button>
      {/if}
    </div>
  {/if}

  <!-- The whole library at a glance. It used to sit below the grid, out of
       sight with many games; these four numbers are what gets read first, so
       they come before the cards. Always there, at zero with no saves or with
       the service stopped: the tour points at it to explain where the bytes
       live. -->
  {#if !loading}
    <div
      data-tour="storage"
      class="panel relative mb-5 grid grid-cols-2 gap-x-4 gap-y-5 px-6 py-5 md:grid-cols-4"
    >
      <div>
        <p class="text-xs text-zinc-500">{$_("dashboard.total_games")}</p>
        <p
          class="mt-1.5 flex items-center gap-2 text-xl font-semibold text-zinc-100"
        >
          <Gamepad2 size={18} class="text-zinc-500" />
          <span class="tabular-nums">{saves.length}</span>
        </p>
      </div>
      <div>
        <p class="text-xs text-zinc-500">{$_("dashboard.total_versions")}</p>
        <p
          class="mt-1.5 flex items-center gap-2 text-xl font-semibold text-zinc-100"
        >
          <Layers size={18} class="text-zinc-500" />
          <span class="tabular-nums">{totalVersions}</span>
        </p>
      </div>
      <div>
        <p class="text-xs text-zinc-500">{$_("dashboard.local_total")}</p>
        <p
          class="mt-1.5 flex items-center gap-2 text-xl font-semibold text-zinc-100"
          title={$_("library.size_local_title")}
        >
          <HardDrive size={18} class="text-zinc-500" />
          <span class="tabular-nums">{formatBytes(localSize)}</span>
        </p>
      </div>
      <div>
        <p class="text-xs text-zinc-500">{$_("dashboard.last_backup")}</p>
        {#if lastBackupAt}
          <p
            class="mt-1.5 flex items-center gap-2 text-xl font-semibold text-zinc-100"
          >
            <Clock size={18} class="text-zinc-500" />
            {$fmtRelativeTime(lastBackupAt, now)}
          </p>
          <p class="mt-0.5 pl-[26px] text-[11px] tabular-nums text-zinc-500">
            {$fmtDateTime(lastBackupAt)}
          </p>
        {:else}
          <p
            class="mt-1.5 flex items-center gap-2 text-xl font-semibold text-zinc-100"
          >
            <Clock size={18} class="text-zinc-500" />
            <span>{$_("dashboard.never_saved")}</span>
          </p>
        {/if}
      </div>
    </div>
  {/if}

  {#if !loading && saves.length > 0}
    <!-- Ya no hay selector de forma de carátula: el tamaño y el encuadre se
         arrastran desde la esquina de cualquier tarjeta, como en la
         biblioteca. -->
    <div class="mb-5 flex flex-wrap items-center gap-x-5 gap-y-3">
      {#if openShelf}
        <ShelfHeader
          shelf={openShelf}
          games={new Set(shelfSaves.map((s) => s.game_slug)).size}
          onBack={() => goShelf(null)}
        />
      {/if}
      <div
        data-nav-layer
        tabindex="-1"
        class="ml-auto flex flex-wrap items-center justify-end gap-x-5 gap-y-3 rounded-lg"
      >
        <div class="flex items-center gap-2 text-xs text-zinc-400">
          <span class="text-zinc-500">{$_("dashboard.sort_label")}</span>
          <Select
            size="sm"
            aria-label={$_("dashboard.sort_label")}
            bind:value={sortBy}
            options={[
              { value: "recent", label: $_("dashboard.sort_recent") },
              { value: "size", label: $_("dashboard.sort_size") },
            ]}
          />
        </div>

        <!-- Max stored versions per game. Server-side, per-user; lowering it
             prunes the oldest versions immediately. -->
        <label
          class="flex items-center gap-2 text-xs text-zinc-400"
          title={$_("dashboard.max_versions_hint")}
        >
          <Layers size={13} class="text-zinc-500" />
          <span class="text-zinc-500">{$_("dashboard.max_versions_label")}</span>
          <input
            type="number"
            min="1"
            max="10000"
            placeholder="∞"
            bind:value={maxVersionsInput}
            disabled={savingMaxVersions}
            class="w-16 rounded-md border border-white/[0.08] bg-zinc-900 px-2 py-1.5 text-xs text-zinc-200 [appearance:textfield] focus:border-emerald-500/40 focus:outline-none disabled:opacity-50 [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
          />
          {#if maxVersionsDirty}
            <Button
              variant="secondary"
              class="!px-2.5 !py-1.5 !text-xs"
              onclick={() => applyMaxVersions(false)}
              loading={savingMaxVersions}
            >
              {$_("dashboard.max_versions_apply")}
            </Button>
          {/if}
        </label>

        <!-- Cupo aparte para las copias que pide el usuario. Sin límite por
             defecto: son pocas y son las que se quieren conservar. -->
        <label
          class="flex items-center gap-2 text-xs text-zinc-400"
          title={$_("dashboard.max_manual_hint")}
        >
          <Pin size={13} class="text-zinc-500" />
          <span class="text-zinc-500">{$_("dashboard.max_manual_label")}</span>
          <input
            type="number"
            min="1"
            max="10000"
            placeholder="∞"
            bind:value={maxManualInput}
            disabled={savingMaxManual}
            class="w-16 rounded-md border border-white/[0.08] bg-zinc-900 px-2 py-1.5 text-xs text-zinc-200 [appearance:textfield] focus:border-emerald-500/40 focus:outline-none disabled:opacity-50 [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
          />
          {#if maxManualDirty}
            <Button
              variant="secondary"
              class="!px-2.5 !py-1.5 !text-xs"
              onclick={() => applyMaxVersions(true)}
              loading={savingMaxManual}
            >
              {$_("dashboard.max_versions_apply")}
            </Button>
          {/if}
        </label>
      </div>
    </div>
  {/if}

  {#if loading}
    <Card>
      <div class="shimmer py-12 text-center text-sm text-zinc-400">
        {$_("common.loading")}
      </div>
    </Card>
  {:else if saves.length === 0}
    <Card>
      <div class="py-16 text-center">
        <div
          class="mx-auto mb-4 flex h-12 w-12 items-center justify-center rounded-full bg-emerald-500/10 text-emerald-400 ring-1 ring-emerald-500/30"
        >
          <RefreshCw size={20} />
        </div>
        <h2 class="text-base font-medium text-zinc-100">
          {$_("dashboard.no_saves_title")}
        </h2>
        <p class="mx-auto mt-2 max-w-md text-sm text-zinc-400">
          {$_("dashboard.no_saves_body")}
        </p>
        <div class="mt-6">
          <Button variant="outline" onclick={() => push("/library")}>
            <Plus size={15} data-anim="pop" />
            {$_("dashboard.add_game")}
          </Button>
        </div>
      </div>
    </Card>
  {:else}
    <!-- Columnas por ancho mínimo, no por breakpoint: ese ancho es justo lo
         que mueve la esquina de arrastre de las tarjetas. -->
    <div
      bind:this={grid}
      data-nav-layer
      tabindex="-1"
      class="grid gap-5 rounded-xl"
      style="grid-template-columns: repeat(auto-fill, minmax(min({cardWidth(
        'dashboard',
      )}px, 100%), 1fr))"
    >
      {#if pages > 1}
        <GridPager
          page={pageIndex}
          {pages}
          onPage={goPage}
          size={PAGE_SIZE}
          total={rows.length}
          peek={(n) =>
            rows.slice(n * PAGE_SIZE, n * PAGE_SIZE + 3).map((r) => {
              const s = r.kind === "item" ? r.item : r.group.items[0];
              return { slug: s.game_slug, name: s.game_slug };
            })}
        />
      {/if}
      {#each pageRows as row, i (row.kind === "item" ? row.item.save_id : shelfKey(row.group.shelf.id))}
        {#if row.kind === "shelf"}
          {@const { shelf, items, games } = row.group}
          {@const last = lastBackupOf(items)}
          <ShelfTile
            {shelf}
            {games}
            covers={items.map((s) => ({
              slug: s.game_slug,
              name: s.shelf?.title ?? s.game_slug,
            }))}
            shape="poster"
            aspect={coverAspect()}
            navStart={i === 0}
            onOpen={() => goShelf(shelf.id)}
          >
            {#if last}
              <p
                class="mt-auto flex items-center gap-1.5 pt-3 text-xs text-zinc-500"
                title={$fmtDateTime(last)}
              >
                <Clock size={12} class="shrink-0" />
                {$fmtRelativeTime(last, now)}
              </p>
            {/if}
          </ShelfTile>
        {:else}
          {@const save = row.item}
          <SaveGameCard
            {save}
            navStart={i === 0}
            {now}
            versions={versionCounts[save.save_id]}
            footprintBytes={footprintsLoaded
              ? (footprints[save.save_id] ?? null)
              : undefined}
            agentRunning={$status.running}
            showLabel={dupSlugs.has(save.game_slug)}
            aspect={coverAspect()}
            onRename={askRename}
            onBackup={backupNow}
            onTogglePause={togglePause}
            onHistory={(s) => push(`/history/${s.save_id}`)}
            removing={!!removing[save.save_id]}
            onDelete={askDelete}
          />
        {/if}
      {/each}
    </div>
  {/if}
</div>

<!-- Lowering the cap below the stored history is destructive — the server
     prunes immediately. The dry-run count feeds this confirmation, so the
     user sees exactly how many versions are about to go. -->
<Modal
  open={!!confirmPrune}
  title={$_("dashboard.max_versions_confirm_title")}
  dismissible={!savingMaxVersions}
  onClose={() => {
    if (!savingMaxVersions) confirmPrune = null;
  }}
>
  {#if confirmPrune}
    <div class="space-y-3 text-sm text-zinc-300">
      <p>
        {$_("dashboard.max_versions_confirm_body", {
          values: { cap: confirmPrune.cap, count: confirmPrune.count },
        })}
      </p>
      <div
        class="flex items-start gap-2 rounded-md border border-amber-500/20 bg-amber-500/5 p-3 text-xs text-amber-200"
      >
        <AlertTriangle size={14} class="mt-0.5 shrink-0" />
        <span>{$_("dashboard.max_versions_confirm_note")}</span>
      </div>
    </div>
  {/if}
  {#snippet footer()}
    <Button
      variant="secondary"
      onclick={() => (confirmPrune = null)}
      disabled={savingMaxVersions}
    >
      {$_("common.cancel")}
    </Button>
    <Button
      variant="danger"
      onclick={confirmPruneAndApply}
      loading={savingMaxVersions}
    >
      {$_("dashboard.max_versions_confirm_apply")}
    </Button>
  {/snippet}
</Modal>

<!-- Rename (display name). Per-device override via the gameNames store; the
     slug that ties detection, covers and the server row together never
     changes. Empty field = revert to the automatic name. -->
<Modal
  open={renameTarget !== null}
  title={$_("dashboard.rename_modal_title")}
  dismissible={!renaming}
  onClose={() => {
    if (!renaming) renameTarget = null;
  }}
>
  <p class="mb-3 text-sm text-zinc-300">
    {$_("dashboard.rename_modal_body")}
  </p>
  <Input
    bind:value={renameDraft}
    placeholder={renameTarget ? $automaticName(renameTarget.game_slug) : ""}
    disabled={renaming}
    onkeydown={(e) => {
      if (e.key === "Enter" && !renaming) void confirmRename();
    }}
  />
  {#snippet footer()}
    <Button
      variant="muted"
      onclick={() => (renameTarget = null)}
      disabled={renaming}
    >
      {$_("common.cancel")}
    </Button>
    <Button variant="outline" onclick={confirmRename} loading={renaming}>
      {$_("common.save")}
    </Button>
  {/snippet}
</Modal>

<!-- Where to delete a game that lives both here and on the server. -->
<Modal
  open={deleteTarget !== null && deleteStep === "choose"}
  title={$_("dashboard.delete_choose_title")}
  description={deleteTarget ? nameOf(deleteTarget) : undefined}
  onClose={() => (deleteTarget = null)}
>
  {#if deleteTarget}
    <div class="space-y-2">
      <button
        type="button"
        data-nav-danger
        onclick={deleteFromMachine}
        class="flex w-full items-start gap-3 rounded-lg border border-white/[0.08] bg-layer-2 p-3 text-left transition-colors hover:border-white/[0.16] hover:bg-layer-hover"
      >
        <HardDrive size={16} class="mt-0.5 shrink-0 text-zinc-400" />
        <span class="min-w-0">
          <span class="block text-sm font-medium text-zinc-100">
            {$_("dashboard.delete_machine")}
          </span>
          <span class="mt-0.5 block text-xs text-zinc-400">
            {$_("dashboard.delete_machine_body")}
          </span>
        </span>
      </button>
      {#if isOnServer(deleteTarget)}
        <button
          type="button"
          data-nav-danger
          onclick={() => (deleteStep = "confirm")}
          class="flex w-full items-start gap-3 rounded-lg border border-white/[0.08] bg-layer-2 p-3 text-left transition-colors hover:border-red-500/40 hover:bg-red-500/5"
        >
          <Cloud size={16} class="mt-0.5 shrink-0 text-red-400" />
          <span class="min-w-0">
            <span class="block text-sm font-medium text-zinc-100">
              {$_("dashboard.delete_server")}
            </span>
            <span class="mt-0.5 block text-xs text-zinc-400">
              {$_("dashboard.delete_server_choice_body")}
            </span>
          </span>
        </button>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (deleteTarget = null)}>
      {$_("common.cancel")}
    </Button>
  {/snippet}
</Modal>

<!-- Deleting from the server has no way back, so it always takes a second,
     explicit click. -->
<Modal
  open={deleteTarget !== null && deleteStep === "confirm"}
  title={$_("dashboard.delete_server_title", {
    values: { name: deleteTarget ? nameOf(deleteTarget) : "" },
  })}
  onClose={() => (deleteTarget = null)}
>
  {#if deleteTarget}
    <div class="space-y-3 text-sm text-zinc-300">
      <p>
        {$_("dashboard.delete_server_body", {
          values: { name: nameOf(deleteTarget) },
        })}
      </p>
      {#if !isCloudOnly(deleteTarget)}
        <!-- `delete_save_completely` also drops the local row, so this
             machine stops tracking it as well. -->
        <p class="text-xs text-zinc-400">
          {$_("dashboard.delete_server_note_tracked")}
        </p>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (deleteTarget = null)}>
      {$_("common.cancel")}
    </Button>
    <Button variant="danger" onclick={deleteFromServer}>
      <Trash2 size={14} />
      {$_("dashboard.delete_server_action")}
    </Button>
  {/snippet}
</Modal>
