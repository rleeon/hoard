<script lang="ts">
  /**
   * Restoring one version over the save, from History or from a game's
   * Versions tab: what will change in the folder, the "back up what is there
   * first" safety (on by default) and the game's config, which stays out
   * unless asked for. A save with no folder on this machine yet (pulled from
   * another one) asks for one first; the backend remembers it.
   *
   * `restoreNow` skips the dialog: the game page's Restore puts the newest
   * version back at once (Dec 2026, "debería restaurar la última versión sin
   * más"). What makes skipping it safe is the backup first, which it never
   * leaves out; `working` tells that button how it goes, since there is no
   * dialog to hold the bar. It ends when the restore does, the question of
   * which folder included: a caller with several saves in line changes `save`
   * for the next one, and the answer to this one would land under it.
   */
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { AlertTriangle, FolderOpen } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import Button from "../../lib/components/Button.svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import * as api from "../../lib/api";
  import { NEEDS_DESTINATION, type RestoreProgress, type SnapshotEntry, type TrackedSave } from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { track } from "../../lib/stores/telemetry";
  import { progressLabel, progressPercent } from "./progress";
  import { fmtNumber } from "../../lib/utils/format";

  let {
    save,
    target,
    onClose,
    onRestored,
    working = $bindable(null),
  }: {
    save: Pick<TrackedSave, "save_id" | "local_path" | "allow_device_local"> | null;
    target: SnapshotEntry | null;
    onClose: () => void;
    onRestored?: () => void;
    working?: string | null;
  } = $props();

  let backupFirst = $state(true);
  // Write the snapshot's config over this machine's as well. Off by default:
  // it carries the resolution, the GPU and the paths of the PC that uploaded
  // the copy, and it is what makes the game blow up. Every restore asks again,
  // unless the game has it settled in its settings (`allow_device_local`),
  // which is exactly for the games where the config and the save are the same
  // file and answering "no" every time restores half of it.
  let allowConfig = $state(false);
  let restoring = $state(false);
  let progress = $state<RestoreProgress | null>(null);
  // What is going to happen to the folder. It is asked for when the dialog opens
  // and downloads nothing: it crosses the version's manifest with what is on
  // disk. `null` while it loads; `failed` when it could not be looked at, in
  // which case the restore is still available.
  let preview = $state<api.RestorePreview | null>(null);
  let previewFailed = $state(false);
  let pickingDestination = $state<SnapshotEntry | null>(null);
  let direct = $state(false);
  $effect(() => {
    const pct = progress ? progressPercent(progress) : null;
    working = direct && restoring ? (pct === null ? $_("console.restoring") : `${$_("console.restoring")} ${$fmtNumber(pct / 100, { style: "percent" })}`) : null;
  });

  export async function restoreNow(snap: SnapshotEntry): Promise<void> {
    if (restoring || !save) return;
    backupFirst = true;
    allowConfig = save.allow_device_local ?? false;
    direct = true;
    try {
      await perform(snap, null);
      if (pickingDestination) await new Promise<void>((done) => (answered = done));
    } finally {
      direct = false;
    }
  }

  /** Lets `restoreNow` go once the folder question is closed, either way. */
  let answered: (() => void) | null = null;
  $effect(() => {
    if (pickingDestination) return;
    answered?.();
    answered = null;
  });

  // Every restore starts from the game's setting: the choice made for ONE
  // restore is not remembered. Set before asking for the preview, and the box
  // reloads it without resetting itself.
  let openedFor: number | null = null;
  $effect(() => {
    const snap = target;
    if (!snap || snap.version_num === openedFor) {
      if (!snap) openedFor = null;
      return;
    }
    openedFor = snap.version_num;
    backupFirst = true;
    allowConfig = save?.allow_device_local ?? false;
    void loadPreview(snap);
  });

  async function loadPreview(snap: SnapshotEntry) {
    preview = null;
    previewFailed = false;
    if (!save) return;
    try {
      const out = await api.previewRestore(save.save_id, snap.version_num, null, allowConfig);
      // Another version may have been opened while this was in flight.
      if (target?.version_num === snap.version_num) preview = out;
    } catch {
      if (target?.version_num === snap.version_num) previewFailed = true;
    }
  }

  let unlisten: UnlistenFn | null = null;
  onMount(async () => {
    unlisten = await listen<RestoreProgress>("restore://progress", (e) => {
      if (e.payload.save_id === save?.save_id) progress = e.payload;
    });
  });
  onDestroy(() => unlisten?.());

  async function perform(snap: SnapshotEntry, destination: string | null) {
    if (!save) return;
    restoring = true;
    progress = null;
    try {
      const out = await api.restoreSnapshot({
        save_id: save.save_id,
        version: snap.version_num,
        backup_first: backupFirst,
        destination_override: destination,
        allow_config: allowConfig,
      });
      const safety = out.safety_version
        ? $_("history.safety_suffix", { values: { version: out.safety_version } })
        : "";
      toastSuccess(
        $_("history.restored_toast", {
          values: { version: snap.version_num, count: out.files_extracted, safety },
        }),
      );
      pickingDestination = null;
      track("restore.manual", { ok: true, backup_first: backupFirst });
      onClose();
      onRestored?.();
    } catch (e) {
      const msg = typeof e === "string" ? e : (e as Error).message;
      // No folder for this save on this machine: the backend says so with a
      // sentinel, and the answer is to ask for one, not to show it.
      if (msg === NEEDS_DESTINATION) {
        pickingDestination = snap;
        onClose();
      } else {
        toastError(msg);
        track("restore.manual", { ok: false, backup_first: backupFirst });
      }
    } finally {
      restoring = false;
      progress = null;
    }
  }

  async function pickAndRestore() {
    if (!pickingDestination) return;
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: $_("history.pick_destination_dialog_title"),
      });
      if (typeof picked !== "string" || picked.length === 0) {
        toastError($_("history.no_destination_picked"));
        return;
      }
      await perform(pickingDestination, picked);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }
</script>

<Modal
  open={!!target}
  title={target ? $_("history.restore_title", { values: { version: target.version_num } }) : ""}
  description={save?.local_path ? $_("history.restore_description", { values: { path: save.local_path } }) : ""}
  dismissible={!restoring}
  onClose={() => {
    if (!restoring) onClose();
  }}
>
  <div class="cx-rs">
    <label class="opt">
      <input type="checkbox" bind:checked={backupFirst} disabled={restoring} />
      <span><b>{$_("history.backup_first_label")}</b><small>{$_("history.backup_first_hint")}</small></span>
    </label>
    <label class="opt">
      <input
        type="checkbox"
        checked={allowConfig}
        disabled={restoring}
        onchange={(e) => {
          allowConfig = (e.currentTarget as HTMLInputElement).checked;
          if (target) void loadPreview(target);
        }}
      />
      <span><b>{$_("history.allow_config_label")}</b><small>{$_("history.allow_config_hint")}</small></span>
    </label>

    {#if !restoring}
      <div class="box">
        <div class="h">{$_("history.preview_title")}</div>
        {#if previewFailed}
          <div>{$_("history.preview_failed")}</div>
        {:else if !preview}
          <div class="dim">{$_("history.preview_loading")}</div>
        {:else if !preview.comparable}
          <div>{$_("history.preview_unavailable")}</div>
        {:else if preview.modified_count === 0 && preview.added_count === 0}
          <div>{$_("history.preview_nothing")}</div>
        {:else}
          {#if preview.modified_count > 0}
            <div class="warn">{$_("history.preview_modified", { values: { count: preview.modified_count } })}</div>
          {/if}
          {#if preview.added_count > 0}
            <div class="acc">{$_("history.preview_added", { values: { count: preview.added_count } })}</div>
          {/if}
          {#if preview.unchanged > 0}
            <div class="dim">{$_("history.preview_unchanged", { values: { count: preview.unchanged } })}</div>
          {/if}
        {/if}
        {#if preview && preview.local_only_count > 0}
          <div class="dim">{$_("history.preview_local_only", { values: { count: preview.local_only_count } })}</div>
        {/if}
      </div>
    {/if}

    {#if progress}
      {@const pct = progressPercent(progress)}
      <div class="cx-rsbar">
        <span>{progressLabel(progress)}</span>
        <i><b class:run={pct === null} style:width={pct === null ? null : `${pct}%`}></b></i>
      </div>
    {/if}

    {#if !restoring}
      <div class="note"><AlertTriangle size="1em" /><span>{$_("history.restore_warning")}</span></div>
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="muted" onclick={onClose} disabled={restoring}>{$_("common.cancel")}</Button>
    <Button variant="primary" onclick={() => target && perform(target, null)} loading={restoring}>
      {$_("history.restore")}
    </Button>
  {/snippet}
</Modal>

<Modal
  open={!!pickingDestination}
  title={$_("history.choose_destination_title")}
  description={$_("history.choose_destination_description")}
  dismissible={!restoring}
  onClose={() => {
    if (!restoring) pickingDestination = null;
  }}
>
  <span></span>
  {#snippet footer()}
    <Button variant="muted" onclick={() => (pickingDestination = null)} disabled={restoring}>
      {$_("common.cancel")}
    </Button>
    <Button variant="primary" onclick={pickAndRestore} loading={restoring}>
      <FolderOpen size="1.05em" />
      {$_("history.browse")}
    </Button>
  {/snippet}
</Modal>
