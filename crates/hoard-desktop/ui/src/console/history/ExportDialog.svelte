<script lang="ts">
  /**
   * Downloads one version of a save into a folder of its own, without touching
   * the save: for taking one file out of it, or keeping a copy anywhere. History
   * offers it on every version; the game's Actions on the newest. The folder
   * picked stays picked while this dialog lives (the visit to that page).
   * Progress arrives on `export://progress`.
   */
  import { onDestroy, onMount } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";
  import { Download, FolderOpen } from "@lucide/svelte";
  import Button from "../../lib/components/Button.svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import PathLink from "../../lib/components/PathLink.svelte";
  import * as api from "../../lib/api";
  import type { RestoreProgress } from "../../lib/api";
  import { toastError } from "../../lib/stores/toasts";
  import { progressLabel, progressPercent } from "./progress";

  /** `slug` names the new folder, as History always did. */
  let { saveId, slug }: { saveId: string; slug: string } = $props();

  let version = $state<number | null>(null);
  let parent = $state<string | null>(null);
  let exporting = $state(false);
  let progress = $state<RestoreProgress | null>(null);
  let exported = $state<api.ExportOutcome | null>(null);

  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  let unlisten: UnlistenFn | null = null;
  onMount(async () => {
    unlisten = await listen<RestoreProgress>("export://progress", (e) => {
      if (e.payload.save_id === saveId) progress = e.payload;
    });
  });
  onDestroy(() => unlisten?.());

  export async function show(v: number): Promise<void> {
    version = v;
    exported = null;
    progress = null;
    if (parent === null) parent = await api.defaultExportFolder().catch(() => null);
  }

  const close = () => {
    if (!exporting) version = null;
  };

  async function choose() {
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        defaultPath: parent ?? undefined,
        title: $_("history.export_pick_title"),
      });
      if (typeof picked === "string" && picked.length > 0) parent = picked;
    } catch (e) {
      toastError(errText(e));
    }
  }

  async function start() {
    if (version === null) return;
    exporting = true;
    progress = null;
    try {
      exported = await api.exportSnapshot({ save_id: saveId, version, name: slug, parent });
    } catch (e) {
      toastError(errText(e));
    } finally {
      exporting = false;
      progress = null;
    }
  }

  async function openExported() {
    if (!exported) return;
    try {
      await api.openFolder(exported.destination);
    } catch (e) {
      toastError(errText(e));
    }
  }
</script>

<Modal
  open={version !== null}
  title={version !== null ? $_("history.export_title", { values: { version } }) : ""}
  description={$_("history.export_description")}
  dismissible={!exporting}
  onClose={close}
>
  <div class="cx-mstack">
    {#if exported}
      <div class="cx-row">
        <div class="min-w-0 flex-1">
          <div class="rt">
            {$_("history.export_done", { values: { count: exported.files_extracted } })}
          </div>
          <div class="rd mono"><PathLink path={exported.destination} /></div>
        </div>
      </div>
    {:else}
      <div class="cx-row">
        <div class="min-w-0 flex-1">
          <div class="rt">{$_("history.export_destination")}</div>
          {#if parent}
            <div class="rd mono"><PathLink path={parent} /></div>
          {:else}
            <div class="rd text-[var(--warn)]">{$_("history.export_no_default")}</div>
          {/if}
        </div>
        <div class="rc">
          <Button variant="muted" onclick={choose} disabled={exporting}>
            <FolderOpen size="1.05em" data-anim="pop" />
            {$_("history.export_change")}
          </Button>
        </div>
      </div>
      <p class="note">{$_("history.export_hint")}</p>
      {#if progress}
        <!-- In ink, not green: a copy on its way is no switch that is on. -->
        <div>
          <p class="note">{progressLabel(progress)}</p>
          {#if progressPercent(progress) !== null}
            <div class="cx-meter ink !w-full !mt-[calc(var(--u)*6)]">
              <i class="transition-all" style:width="{progressPercent(progress)}%"></i>
            </div>
          {:else}
            <div class="cx-meter ink !w-full !mt-[calc(var(--u)*6)]">
              <i class="w-1/3 animate-pulse"></i>
            </div>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    {#if exported}
      <Button variant="muted" onclick={() => (version = null)}>
        {$_("common.close")}
      </Button>
      <Button onclick={openExported}>
        <FolderOpen size="1.05em" data-anim="pop" />
        {$_("history.export_open_folder")}
      </Button>
    {:else}
      <Button variant="muted" onclick={close} disabled={exporting}>
        {$_("common.cancel")}
      </Button>
      <Button onclick={start} loading={exporting} disabled={!parent}>
        {#if !exporting}
          <Download size="1.05em" data-anim="drop" />
        {/if}
        {$_("history.export")}
      </Button>
    {/if}
  {/snippet}
</Modal>
