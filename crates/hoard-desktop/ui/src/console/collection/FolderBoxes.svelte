<script lang="ts">
  /**
   * How one folder is backed up, in four boxes over its versions: where it is,
   * which file types go, its preset and how many versions are kept. Each says
   * what it is set to and opens its own dialog. A folder that is only in the
   * cloud has just the last one: the other three are this machine's.
   */
  import { FolderOpen } from "@lucide/svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";

  import * as api from "../../lib/api";
  import type { TrackedSave } from "../../lib/api";
  import Button from "../../lib/components/Button.svelte";
  import FileTypesButton from "../../lib/components/FileTypesButton.svelte";
  import Input from "../../lib/components/Input.svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import SaveVersionCap from "../../lib/components/SaveVersionCap.svelte";
  import { prefs } from "../../lib/stores/prefs";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import Dialog from "../Dialog.svelte";

  let {
    save,
    onChanged,
    onPruned,
  }: {
    save: TrackedSave;
    onChanged: () => unknown;
    /** A lower cap deleted versions. */
    onPruned: () => void;
  } = $props();

  const local = $derived(!save.orphan && !!save.local_path);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  /** The end of the path, which is what tells two folders apart. */
  function tail(path: string): string {
    const parts = path.split(/[\\/]+/).filter(Boolean);
    return parts.length > 2 ? `…/${parts.slice(-2).join("/")}` : path;
  }

  // ---- the folder

  let editing = $state(false);
  let path = $state("");
  let savingPath = $state(false);

  function editPath() {
    path = save.local_path;
    editing = true;
  }
  async function browse() {
    try {
      const picked = await openDialog({ directory: true, multiple: false, title: $_("history.edit_folder_title") });
      if (typeof picked === "string" && picked) path = picked;
    } catch (e) {
      toastError(errText(e));
    }
  }
  async function savePath() {
    if (!path.trim()) {
      toastError($_("history.path_empty"));
      return;
    }
    savingPath = true;
    try {
      await api.setSaveLocalPath(save.save_id, path.trim());
      toastSuccess($_("history.path_updated"));
      editing = false;
      await onChanged();
    } catch (e) {
      toastError(errText(e));
    } finally {
      savingPath = false;
    }
  }

  // ---- the preset

  let presets = $state<string[]>([]);
  let choosing = $state(false);
  /** The one just picked, until the list of saves comes back with it. */
  let picked = $state<string | null>(null);
  const preset = $derived(picked ?? save.preset ?? "standard");

  $effect(() => {
    api
      .listSavePresets()
      .then((p) => (presets = p))
      .catch(() => {});
  });

  /** "Standard" says what Settings makes of it for this folder: the seconds it
   *  waits, or that it copies once the game closes, or not at all. */
  function presetDesc(p: string): string {
    if (p !== "standard") return $_(`presets.${p}.desc`);
    if ($prefs?.manual_only) return $_("presets.standard.desc_manual");
    if (save.backup_on_close ?? $prefs?.backup_on_close) return $_("presets.standard.desc_closing");
    return $_("presets.standard.desc", { values: { n: $prefs?.backup_wait_secs ?? 5 } });
  }

  async function setPreset(p: string) {
    choosing = false;
    if (p === preset) return;
    picked = p;
    try {
      // "standard" is having none.
      await api.setSavePreset(save.save_id, p === "standard" ? null : p);
      toastSuccess($_("presets.updated"));
      await onChanged();
    } catch (e) {
      toastError(errText(e));
    } finally {
      picked = null;
    }
  }
</script>

<div class="cx-boxes">
  {#if local}
    <button type="button" class="cx-box" data-tip={$_("tip.edit_folder")} onclick={editPath}>
      <small>{$_("console.versions_folder")}</small><b>{tail(save.local_path)}</b>
    </button>
    <FileTypesButton
      saveId={save.save_id}
      localPath={save.local_path}
      gameSlug={save.game_slug}
      legacyAllowConfig={save.allow_device_local === true}
      onSaved={() => void onChanged()}
    />
    {#if presets.length > 0}
      <button type="button" class="cx-box" data-tip={presetDesc(preset)} onclick={() => (choosing = true)}>
        <small>{$_("presets.label")}</small><b>{$_(`presets.${preset}.label`)}</b>
      </button>
    {/if}
  {/if}
  <SaveVersionCap saveId={save.save_id} {onPruned} />
</div>

<Dialog open={choosing} title={$_("presets.label")} onClose={() => (choosing = false)}>
  <p>{$_("presets.about")}</p>
  {#each presets as p (p)}
    <button type="button" class="cx-choice" aria-pressed={p === preset} data-nav-start={p === preset ? "" : undefined} onclick={() => void setPreset(p)}>
      <div>
        <div class="rt">{$_(`presets.${p}.label`)}</div>
        <div class="rd">{presetDesc(p)}</div>
      </div>
    </button>
  {/each}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" onclick={() => (choosing = false)}>{$_("common.close")}</button>
  {/snippet}
</Dialog>

<Modal
  open={editing}
  title={$_("history.edit_folder_title")}
  description={$_("history.edit_folder_description")}
  dismissible={!savingPath}
  onClose={() => {
    if (!savingPath) editing = false;
  }}
>
  <div class="flex items-end gap-[calc(var(--u)*10)]">
    <div class="min-w-0 flex-1">
      <Input
        label={$_("history.save_folder_label")}
        bind:value={path}
        placeholder="/home/you/.local/share/Game/Saves"
        disabled={savingPath}
      />
    </div>
    <Button variant="muted" onclick={browse} disabled={savingPath}>
      <FolderOpen size="1.05em" data-anim="pop" />
      {$_("history.browse")}
    </Button>
  </div>
  {#snippet footer()}
    <Button variant="muted" onclick={() => (editing = false)} disabled={savingPath}>{$_("common.cancel")}</Button>
    <Button onclick={savePath} loading={savingPath}>{$_("history.update_folder")}</Button>
  {/snippet}
</Modal>
