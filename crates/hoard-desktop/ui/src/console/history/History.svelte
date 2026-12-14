<script lang="ts">
  /**
   * History, per-save timeline of snapshots with restore + soft-delete, in
   * the console: opened from a game's page, and B goes back to it.
   *
   * The shell hands over `saveId` from the route; we look it up in the
   * tracked-saves list for the header info, then fetch the full snapshot
   * list from the server.
   *
   * Restoring is `RestoreDialog`, shared with the game's Versions tab.
   * Deletion is soft on the server side, items go to a recoverable trash for
   * `retention_days`.
   */
  import { onMount } from "svelte";
  import { replace } from "svelte-spa-router";
  import { customNames } from "../../lib/stores/gameNames";
  import { prettifySlug } from "../../lib/utils/format";
  import Stepper from "../settings/Stepper.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import {
    ArrowLeft,
    UploadCloud,
    Download,
    RotateCcw,
    Trash2,
    Pin,
    PauseCircle,
    PlayCircle,
    Edit3,
    ChevronDown,
    ChevronRight,
    FolderOpen,
    Snowflake,
    RotateCw,
  } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { fmtDate, fmtDateTime } from "../../lib/utils/format";

  import Button from "../../lib/components/Button.svelte";
  import LearnedFiles from "../../lib/components/LearnedFiles.svelte";
  import FileTypesButton from "../../lib/components/FileTypesButton.svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import SaveVersionCap from "../../lib/components/SaveVersionCap.svelte";
  import Input from "../../lib/components/Input.svelte";
  import Cover from "../../lib/components/Cover.svelte";
  import RestoreDialog from "./RestoreDialog.svelte";
  import ExportDialog from "./ExportDialog.svelte";
  import * as api from "../../lib/api";
  import type {
    SnapshotEntry,
    SnapshotDetail,
    TrackedSave,
  } from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";

  import {
    isCloudLoggedIn,
    archivedSaves,
    refreshArchivedSaves,
    reactivateAndRefresh,
  } from "../../lib/stores/cloud";

  let { saveId }: { saveId: string } = $props();

  // Opened only from a game's page, and that is where Back goes: the
  // Collection keeps the game chosen. Not `pop()`: a window rebuilt from the
  // tray reopens straight on this page, with nothing behind it.
  const back = () => replace("/collection");

  // B (Escape) anywhere on the page goes back, unless a dialog or a list
  // popped over it has it first.
  let page = $state<HTMLElement>();
  $effect(() => {
    const el = page;
    if (!el) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      if ((e.target as HTMLElement).closest('[role="dialog"], [data-nav-popup], input, textarea')) return;
      e.preventDefault();
      back();
    };
    el.addEventListener("keydown", onKey);
    return () => el.removeEventListener("keydown", onKey);
  });


  let save = $state<TrackedSave | null>(null);
  const gameName = $derived(save ? ($customNames[save.game_slug] ?? prettifySlug(save.game_slug)) : "");
  let snapshots = $state<SnapshotEntry[]>([]);
  let includeDeleted = $state(false);
  let loading = $state(true);
  let expanded = $state<Record<number, boolean>>({});
  let detailCache = $state<Record<number, SnapshotDetail>>({});

  // The version being restored (`RestoreDialog`).
  let restoreTarget = $state<SnapshotEntry | null>(null);

  // Downloading a version into a folder of its own (`./ExportDialog.svelte`).
  let exporter = $state<ExportDialog>();

  function openRestore(snap: SnapshotEntry) {
    restoreTarget = snap;
  }

  let deleteTarget = $state<SnapshotEntry | null>(null);
  let deleting = $state(false);

  // Multi-select for bulk deletion. Keys are version numbers; only live
  // (non-trashed) rows are selectable. Cleared on every hydrate so a stale
  // selection can never reference versions that no longer exist.
  let selected = $state<Set<number>>(new Set());
  let bulkConfirm = $state(false);
  let bulkDeleting = $state(false);

  const selectableVersions = $derived(
    snapshots.filter((s) => !s.deleted_at).map((s) => s.version_num),
  );
  const allSelected = $derived(
    selectableVersions.length > 0 &&
      selectableVersions.every((v) => selected.has(v)),
  );

  function toggleSelected(version: number) {
    const next = new Set(selected);
    if (next.has(version)) next.delete(version);
    else next.add(version);
    selected = next;
  }

  function toggleSelectAll() {
    selected = allSelected ? new Set() : new Set(selectableVersions);
  }

  async function confirmBulkDelete() {
    if (selected.size === 0) return;
    bulkDeleting = true;
    // Oldest first, so a mid-loop failure leaves the newest history intact.
    const versions = [...selected].sort((a, b) => a - b);
    let failed = 0;
    try {
      for (const version of versions) {
        try {
          await api.deleteSnapshot(saveId, version);
        } catch (e) {
          failed += 1;
          console.warn(`bulk delete: v${version} failed:`, e);
        }
      }
      if (failed > 0) {
        toastError(
          $_("history.bulk_delete_partial", {
            values: { done: versions.length - failed, failed },
          }),
        );
      } else {
        toastSuccess(
          $_("history.bulk_deleted_toast", {
            values: { count: versions.length },
          }),
        );
      }
      bulkConfirm = false;
      await hydrate();
    } finally {
      bulkDeleting = false;
    }
  }

  let editingPath = $state(false);
  let newPath = $state("");
  let savingPath = $state(false);

  let togglingPause = $state(false);
  let backingUp = $state(false);
  let reactivating = $state(false);

  // Localised hard-delete date if this save is frozen in the black box, else
  // null. Reads `$archivedSaves` so it re-derives when the map refreshes.
  const purgeDate = $derived.by(() => {
    const iso = $archivedSaves[saveId];
    return iso ? $fmtDate(iso) : null;
  });

  // Sync presets, the catalog comes from the backend; `savingPreset` gates
  // the selector while a change is in flight.
  let presets = $state<string[]>([]);
  let savingPreset = $state(false);


  onMount(async () => {
    api
      .listSavePresets()
      .then((p) => (presets = p))
      .catch(() => (presets = []));
    void refreshArchivedSaves();
    // Local and cheap; if it fails, the groups go without their hours line.
    api
      .listPlaytime()
      .then((p) => (playtime = p))
      .catch(() => (playtime = null));
    await hydrate();
  });

  async function hydrate() {
    loading = true;
    selected = new Set();
    try {
      const [tracked, snaps] = await Promise.all([
        api.listTrackedSaves(),
        api.listSaveSnapshots(saveId, includeDeleted),
      ]);
      save = tracked.find((s) => s.save_id === saveId) ?? null;
      // Newest first, server returns them descending too, but be defensive.
      snapshots = snaps.sort((a, b) => b.version_num - a.version_num);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      loading = false;
    }
  }

  async function toggleExpanded(version: number) {
    expanded = { ...expanded, [version]: !expanded[version] };
    if (expanded[version] && !detailCache[version]) {
      try {
        const d = await api.saveSnapshotDetail(saveId, version);
        detailCache = { ...detailCache, [version]: d };
      } catch (e) {
        toastError(typeof e === "string" ? e : (e as Error).message);
      }
    }
  }

  // Hours played per day, computed locally by the agent (it touches no network).
  // Each group's header can then say how long THAT day was spent on THIS game,
  // which is the context a date alone never gives.
  let playtime = $state<api.PlaytimeSummary | null>(null);

  const playedByDay = $derived.by(() => {
    const slug = save?.game_slug;
    const daily = playtime?.daily_by_game;
    const out: Record<string, number> = {};
    if (!slug || !daily) return out;
    for (const [day, games] of Object.entries(daily)) {
      const secs = games[slug];
      if (secs) out[day] = secs;
    }
    return out;
  });

  /** A LOCAL day key (`YYYY-MM-DD`), the same shape playtime uses. */
  function dayKey(iso: string): string {
    const d = new Date(iso);
    const pad = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  }

  type SnapshotGroup = {
    key: string;
    label: string;
    snaps: SnapshotEntry[];
    playedSecs: number;
  };

  /** The list, split by day.
   *
   *  A game that autosaves every minute produces forty identical rows, and reading
   *  them as a flat list is reading a wall. Grouped by day, the burst reads as what
   *  it was: an afternoon playing. */
  const groups = $derived.by<SnapshotGroup[]>(() => {
    const out: SnapshotGroup[] = [];
    let current: SnapshotGroup | null = null;
    for (const snap of snapshots) {
      const key = dayKey(snap.created_at);
      if (!current || current.key !== key) {
        current = {
          key,
          label: dayLabel(snap.created_at),
          snaps: [],
          playedSecs: playedByDay[key] ?? 0,
        };
        out.push(current);
      }
      current.snaps.push(snap);
    }
    return out;
  });

  function dayLabel(iso: string): string {
    const key = dayKey(iso);
    const today = dayKey(new Date().toISOString());
    if (key === today) return $_("history.group_today");
    const yesterday = new Date();
    yesterday.setDate(yesterday.getDate() - 1);
    if (key === dayKey(yesterday.toISOString()))
      return $_("history.group_yesterday");
    return $fmtDate(iso, {
      weekday: "long",
      day: "numeric",
      month: "long",
    });
  }

  function formatDuration(secs: number): string {
    const h = Math.floor(secs / 3600);
    const m = Math.round((secs % 3600) / 60);
    if (h > 0) return $_("history.dur_hm", { values: { h, m } });
    return $_("history.dur_m", { values: { m: Math.max(m, 1) } });
  }

  /** Signed bytes: how much more (or less) this version weighs than the previous
   *  one. The sign is half the information, since "+2 MB" and "-2 MB" tell opposite
   *  stories about the same save. */
  function formatDelta(n: number): string {
    const sign = n < 0 ? "-" : "+";
    return `${sign}${formatBytes(Math.abs(n))}`;
  }

  /** Which version each row is compared against: the previous one present in the
   *  list. A bare "-29 MB" says nothing; "29 MB less than v41" does. */
  const previousVersion = $derived.by(() => {
    const out: Record<number, number> = {};
    for (let i = 0; i < snapshots.length - 1; i++) {
      out[snapshots[i].version_num] = snapshots[i + 1].version_num;
    }
    return out;
  });

  function formatBytes(n: number): string {
    if (n < 1024) return `${n} B`;
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
    return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function formatRelative(iso: string): string {
    const t = new Date(iso).getTime();
    const diff = (Date.now() - t) / 1000;
    if (diff < 60) return $_("history.relative_just_now");
    if (diff < 3600)
      return $_("history.relative_minutes", {
        values: { count: Math.floor(diff / 60) },
      });
    if (diff < 86400)
      return $_("history.relative_hours", {
        values: { count: Math.floor(diff / 3600) },
      });
    if (diff < 86400 * 7)
      return $_("history.relative_days", {
        values: { count: Math.floor(diff / 86400) },
      });
    return $fmtDate(iso);
  }

  function formatAbsolute(iso: string): string {
    return $fmtDateTime(iso, { month: "short", day: "numeric" });
  }

  /** Compact ISO-ish stamp for the snapshot label, e.g. "2026-05-08 14:30".
   *  Locale-aware date+time but with explicit numeric components so the
   *  result is sortable and unambiguous across regions. */
  function snapshotStamp(iso: string): string {
    const d = new Date(iso);
    const pad = (n: number) => String(n).padStart(2, "0");
    return (
      `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ` +
      `${pad(d.getHours())}:${pad(d.getMinutes())}`
    );
  }

  async function confirmDelete() {
    if (!deleteTarget) return;
    deleting = true;
    try {
      await api.deleteSnapshot(saveId, deleteTarget.version_num);
      toastSuccess(
        $isCloudLoggedIn
          ? $_("history.cloud_deleted_toast")
          : $_("history.trashed_toast", {
              values: { version: deleteTarget.version_num },
            }),
      );
      deleteTarget = null;
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      deleting = false;
    }
  }

  async function recover(version: number) {
    try {
      await api.undeleteSnapshot(saveId, version);
      toastSuccess($_("history.recovered_toast", { values: { version } }));
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  async function backupNow() {
    backingUp = true;
    try {
      await api.backupNow(saveId);
      toastSuccess($_("dashboard.backup_queued"));
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      backingUp = false;
    }
  }

  async function reactivate() {
    if (!save || reactivating) return;
    reactivating = true;
    try {
      await reactivateAndRefresh(saveId);
      toastSuccess(
        $_("archived.reactivated_toast", {
          values: { name: save.game_slug },
        }),
      );
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      reactivating = false;
    }
  }

  async function togglePause() {
    if (!save) return;
    togglingPause = true;
    try {
      const next = !save.paused;
      await api.setSavePaused(saveId, next);
      toastSuccess(
        next ? $_("history.tracking_paused") : $_("history.tracking_resumed"),
      );
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      togglingPause = false;
    }
  }

  async function changePreset(value: string) {
    if (!save) return;
    // The selector emits "standard" for the inherit-global option; the
    // backend treats that (and null) as clearing the override.
    const next = value === "standard" ? null : value;
    savingPreset = true;
    try {
      await api.setSavePreset(saveId, next);
      toastSuccess($_("presets.updated"));
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      savingPreset = false;
    }
  }


  async function commitPath() {
    if (!newPath.trim()) {
      toastError($_("history.path_empty"));
      return;
    }
    savingPath = true;
    try {
      await api.setSaveLocalPath(saveId, newPath.trim());
      toastSuccess($_("history.path_updated"));
      editingPath = false;
      await hydrate();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      savingPath = false;
    }
  }

  /** Open an OS folder dialog and pipe the result into the Edit-folder
   *  input. We don't auto-submit so the user can still tweak the path
   *  string before confirming. */
  async function browseEditFolder() {
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: $_("history.edit_folder_title"),
      });
      if (typeof picked === "string" && picked.length > 0) {
        newPath = picked;
      }
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  $effect(() => {
    if (editingPath && save && !newPath) newPath = save.local_path;
  });

  // Toggle "show deleted" → re-fetch.
  $effect(() => {
    // Reading `includeDeleted` here makes Svelte rerun this effect when it
    // flips. We don't await, fire and forget.
    void includeDeleted;
    if (saveId) hydrate();
  });

</script>

<div
  class="cx-page scroll cx-history"
  data-nav-region
  role="region"
  aria-label={$_("history.versions")}
  data-back="console.hint_back"
  bind:this={page}
>
  <header class="cx-sthead">
    <button type="button" class="cx-btn muted" onclick={back}
      ><ArrowLeft size="1.05em" />{$_("common.back")}</button
    >
  </header>

  {#if loading && !save}
    <p class="cx-empty">{$_("common.loading")}</p>
  {:else if !save}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("history.not_found")}</div>
        <div class="rd">{$_("history.not_found_hint")}</div>
      </div>
    </div>
  {:else}
    {@const local = !save.orphan && !!save.local_path}
    <div class="cx-histhead">
      <Cover slug={save.game_slug} name={gameName} class="cover" />
      <div>
        <h1>{gameName}</h1>
        <div class="cx-meta">
          <span>{save.name ?? save.label}</span>
          {#if save.paused}<span class="cx-tag warn">{$_("history.paused")}</span>{/if}
          {#if purgeDate}<span class="cx-tag warn">{$_("archived.badge")}</span>{/if}
          <span>{$_("history.versions_count", { values: { count: snapshots.length } })}</span>
          {#if save.last_backup_at}
            <span>{$_("history.last_activity", { values: { when: formatRelative(save.last_backup_at) } })}</span>
          {/if}
        </div>
        {#if save.local_path}<div class="rd mono"><PathLink path={save.local_path} /></div>{/if}
      </div>
    </div>

    <div class="cx-acts" data-nav-start>
      <button type="button" class="cx-btn" disabled={backingUp} data-tip={$_("tip.back_up")} onclick={backupNow}
        ><UploadCloud size="1.05em" />{$_("history.back_up_now")}</button
      >
      <button
        type="button"
        class="cx-btn muted"
        disabled={togglingPause || !local}
        data-tip={local ? (save.paused ? undefined : $_("tip.pause")) : $_("common.cloud_only_no_local")}
        onclick={togglePause}
      >
        {#if save.paused}<PlayCircle size="1.05em" />{$_("history.resume_tracking")}{:else}<PauseCircle
            size="1.05em"
          />{$_("history.pause_tracking")}{/if}
      </button>
      <button type="button" class="cx-btn muted" data-tip={$_("tip.edit_folder")} onclick={() => (editingPath = true)}
        ><Edit3 size="1.05em" />{$_("history.edit_folder")}</button
      >
      <!-- A cloud-only row has no entry on this machine, so no folder to pick
           types for. -->
      <FileTypesButton
        {saveId}
        localPath={save.local_path ?? ""}
        gameSlug={save.game_slug}
        disabled={!local}
        legacyAllowConfig={save.allow_device_local === true}
        onSaved={hydrate}
      />
    </div>

    {#if purgeDate}
      <div class="cx-row warn">
        <div>
          <div class="rt"><Snowflake size="1em" />{$_("archived.banner_title")}</div>
          <div class="rd">{$_("archived.banner_body", { values: { date: purgeDate } })}</div>
        </div>
        <div class="rc">
          <button type="button" class="cx-btn" disabled={reactivating} onclick={reactivate}
            ><RotateCw size="1.05em" />{reactivating ? $_("archived.reactivating") : $_("archived.reactivate")}</button
          >
        </div>
      </div>
    {/if}

    {#if presets.length > 0}
      <div class="cx-row">
        <div>
          <div class="rt">{$_("presets.label")}</div>
          {#if save.preset}<div class="rd">{$_(`presets.${save.preset}.desc`)}</div>{/if}
        </div>
        <div class="rc">
          <Stepper
            value={save.preset ?? "standard"}
            options={presets}
            label={(p) => $_(`presets.${p}.label`)}
            onchange={(v) => changePreset(v)}
            disabled={savingPreset || !local}
            tip={$_(`presets.${save.preset ?? "standard"}.desc`)}
          />
        </div>
      </div>
    {/if}

    {#if local}
      <LearnedFiles localPath={save.local_path} gameSlug={save.game_slug} />
    {/if}
    <SaveVersionCap {saveId} onPruned={hydrate} />

    <div class="cx-grp">{$_("history.versions")}</div>
    <div class="cx-histbar">
      {#if selectableVersions.length > 0}
        <button type="button" class="cx-chip" aria-pressed={allSelected} onclick={toggleSelectAll}
          >{$_("history.select_all")}</button
        >
      {/if}
      <button
        type="button"
        class="cx-chip"
        aria-pressed={includeDeleted}
        data-tip={$_("tip.show_recoverable")}
        onclick={() => (includeDeleted = !includeDeleted)}
        >{$_("history.show_recoverable")}</button
      >
      {#if selected.size > 0}
        <span class="sp"></span>
        <span class="count">{$_("history.selected_count", { values: { count: selected.size } })}</span>
        <button type="button" class="cx-btn muted" disabled={bulkDeleting} onclick={() => (selected = new Set())}
          >{$_("common.cancel")}</button
        >
        <button type="button" class="cx-btn danger" data-nav-danger disabled={bulkDeleting} onclick={() => (bulkConfirm = true)}
          ><Trash2 size="1.05em" />{$_("history.delete_selected")}</button
        >
      {/if}
    </div>

    {#if snapshots.length === 0}
      <div class="cx-row">
        <div>
          <div class="rt">{$_("history.no_backups_title")}</div>
          <div class="rd">{$_("history.no_backups_body")}</div>
        </div>
      </div>
    {:else}
      {#each groups as group (group.key)}
        <div class="cx-histday">
          <span class="d">{group.label}</span>
          <span>{$_("history.versions_count", { values: { count: group.snaps.length } })}</span>
          {#if group.playedSecs > 0}
            <span>{$_("history.played_time", { values: { time: formatDuration(group.playedSecs) } })}</span>
          {/if}
        </div>
        {#each group.snaps as snap (snap.version_num)}
          {@const isOpen = expanded[snap.version_num] ?? false}
          {@const isDeleted = !!snap.deleted_at}
          {@const insight = snap.insight}
          {@const vs = previousVersion[snap.version_num]
            ? $_("history.delta_vs", { values: { version: previousVersion[snap.version_num] } })
            : $_("history.delta_vs_previous")}
          <div class="cx-row cx-version" class:gone={isDeleted}>
            {#if !isDeleted}
              <button
                type="button"
                class="cx-check"
                role="checkbox"
                aria-checked={selected.has(snap.version_num)}
                aria-label={$_("history.select_version", { values: { version: snap.version_num } })}
                data-tip={$_("tip.select_version")}
                onclick={() => toggleSelected(snap.version_num)}
              ></button>
            {/if}
            <div>
              <div class="rt">
                {#if insight?.t}
                  <span data-tip={insight.p ?? insight.t}>{insight.t}</span>
                {:else}
                  <span data-tip={formatAbsolute(snap.created_at)}
                    >{$_("history.snapshot_label", {
                      values: { version: snap.version_num, date: snapshotStamp(snap.created_at) },
                    })}</span
                  >
                {/if}
                {#if snap.is_pinned}<Pin size="0.9em" />{:else if snap.keeper}<span
                    class="cx-tag on"
                    data-tip={$_("history.keeper_hint")}>{$_("history.keeper")}</span
                  >{/if}
                {#if isDeleted}<span class="cx-tag warn">{$_("history.recoverable")}</span>{/if}
              </div>
              <div class="rd">
                v{snap.version_num} · <span data-tip={formatAbsolute(snap.created_at)}>{formatRelative(snap.created_at)}</span
                >{#if snap.device_name}&nbsp;· {snap.device_name}{/if}
                {#if insight && (insight.c || insight.r || insight.d)}
                  {#if insight.c}&nbsp;· <span data-tip={vs}>{$_("history.changed_files", { values: { count: insight.c } })}</span>{/if}
                  {#if insight.r}&nbsp;· <span data-tip={vs}>{$_("history.removed_files", { values: { count: insight.r } })}</span>{/if}
                  {#if insight.d}&nbsp;· <span data-tip={vs}>{formatDelta(insight.d)}</span>{/if}
                {:else}
                  &nbsp;· {$_("history.files_count", { values: { count: snap.file_count } })} · {formatBytes(snap.total_size_bytes)}
                {/if}
                {#if insight?.t && (insight.n ?? 0) > 1}
                  &nbsp;· {$_("history.more_saves", { values: { count: (insight.n ?? 1) - 1 } })}
                {/if}
              </div>
              {#if isOpen}
                <div class="cx-files">
                  <div class="rd">
                    {$_("history.files_count", { values: { count: snap.file_count } })} · {formatBytes(snap.total_size_bytes)}
                  </div>
                  {#if detailCache[snap.version_num]}
                    {#each detailCache[snap.version_num].files as f (f.relative_path)}
                      <div class="f mono"><span>{f.relative_path}</span><span>{formatBytes(f.size_bytes)}</span></div>
                    {:else}
                      <div class="rd">{$isCloudLoggedIn ? $_("history.cloud_no_file_index") : $_("history.no_files")}</div>
                    {/each}
                  {:else}
                    <div class="rd">{$_("history.loading_files")}</div>
                  {/if}
                </div>
              {/if}
            </div>
            <div class="rc">
              <button
                type="button"
                class="cx-btn muted"
                aria-label={isOpen ? $_("history.collapse") : $_("history.expand")}
                aria-expanded={isOpen}
                data-tip={$_("tip.files")}
                onclick={() => toggleExpanded(snap.version_num)}
                >{#if isOpen}<ChevronDown size="1.05em" />{:else}<ChevronRight size="1.05em" />{/if}</button
              >
              {#if isDeleted}
                <button type="button" class="cx-btn muted" data-tip={$_("tip.recover")} onclick={() => recover(snap.version_num)}
                  ><RotateCcw size="1.05em" />{$_("history.recover")}</button
                >
              {:else}
                <button type="button" class="cx-btn muted" data-tip={$_("tip.export")} onclick={() => exporter?.show(snap.version_num)}
                  ><Download size="1.05em" />{$_("history.export")}</button
                >
                <button type="button" class="cx-btn" data-tip={$_("tip.restore_version")} onclick={() => openRestore(snap)}
                  ><RotateCcw size="1.05em" />{$_("history.restore")}</button
                >
                <button
                  type="button"
                  class="cx-btn muted"
                  aria-label={$_("history.delete_aria")}
                  data-tip={$_("tip.delete_version")}
                  onclick={() => (deleteTarget = snap)}><Trash2 size="1.05em" /></button
                >
              {/if}
            </div>
          </div>
        {/each}
      {/each}
    {/if}
  {/if}
</div>

<ExportDialog bind:this={exporter} {saveId} slug={save?.game_slug ?? ""} />

<RestoreDialog {save} target={restoreTarget} onClose={() => (restoreTarget = null)} onRestored={hydrate} />

<!-- Delete confirmation -->
<Modal
  open={!!deleteTarget}
  title={deleteTarget
    ? $isCloudLoggedIn
      ? $_("history.cloud_delete_title")
      : $_("history.delete_title", {
          values: { version: deleteTarget.version_num },
        })
    : ""}
  description={$isCloudLoggedIn
    ? $_("history.cloud_delete_description")
    : $_("history.delete_description")}
  dismissible={!deleting}
  onClose={() => {
    if (!deleting) deleteTarget = null;
  }}
>
  <p>
    {$isCloudLoggedIn
      ? $_("history.cloud_delete_body")
      : $_("history.delete_body")}
  </p>
  {#snippet footer()}
    <Button
      variant="muted"
      onclick={() => (deleteTarget = null)}
      disabled={deleting}
    >
      {$_("common.cancel")}
    </Button>
    <Button
      variant={$isCloudLoggedIn ? "danger" : "secondary"}
      onclick={confirmDelete}
      loading={deleting}
    >
      {$isCloudLoggedIn
        ? $_("history.cloud_delete_confirm")
        : $_("history.send_to_trash")}
    </Button>
  {/snippet}
</Modal>

<!-- Bulk delete confirmation -->
<Modal
  open={bulkConfirm}
  title={$_("history.bulk_delete_title", {
    values: { count: selected.size },
  })}
  description={$isCloudLoggedIn
    ? $_("history.cloud_delete_description")
    : $_("history.delete_description")}
  dismissible={!bulkDeleting}
  onClose={() => {
    if (!bulkDeleting) bulkConfirm = false;
  }}
>
  <p>
    {$_("history.bulk_delete_body", { values: { count: selected.size } })}
    {$isCloudLoggedIn
      ? $_("history.cloud_delete_body")
      : $_("history.delete_body")}
  </p>
  {#snippet footer()}
    <Button
      variant="muted"
      onclick={() => (bulkConfirm = false)}
      disabled={bulkDeleting}
    >
      {$_("common.cancel")}
    </Button>
    <Button
      variant={$isCloudLoggedIn ? "danger" : "secondary"}
      onclick={confirmBulkDelete}
      loading={bulkDeleting}
    >
      {$isCloudLoggedIn
        ? $_("history.cloud_delete_confirm")
        : $_("history.send_to_trash")}
    </Button>
  {/snippet}
</Modal>

<!-- Edit local path -->
<Modal
  open={editingPath}
  title={$_("history.edit_folder_title")}
  description={$_("history.edit_folder_description")}
  dismissible={!savingPath}
  onClose={() => {
    if (!savingPath) editingPath = false;
  }}
>
  <div class="flex items-end gap-[calc(var(--u)*10)]">
    <div class="min-w-0 flex-1">
      <Input
        label={$_("history.save_folder_label")}
        bind:value={newPath}
        placeholder="/home/you/.local/share/Game/Saves"
        disabled={savingPath}
      />
    </div>
    <Button
      variant="muted"
      onclick={browseEditFolder}
      disabled={savingPath}
    >
      <FolderOpen size="1.05em" data-anim="pop" />
      {$_("history.browse")}
    </Button>
  </div>
  {#snippet footer()}
    <Button
      variant="muted"
      onclick={() => (editingPath = false)}
      disabled={savingPath}
    >
      {$_("common.cancel")}
    </Button>
    <Button onclick={commitPath} loading={savingPath}>
      {$_("history.update_folder")}
    </Button>
  {/snippet}
</Modal>

