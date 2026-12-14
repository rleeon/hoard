<script lang="ts">
  /**
   * "Files Hoard backs up", on a save whose folder holds the whole game.
   *
   * Such a folder is in learn mode (`hoard_agent::learned`): only what the game
   * was seen to write while it ran, and what the catalogue names, goes up. This
   * says how much of the folder that is, lists it, and lets the user take a file
   * out or put one in; their choice wins over what was learned. Nothing shows
   * for a folder the backup takes whole.
   */
  import { FilePlus2, Undo2, X } from "@lucide/svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";

  import * as api from "../api";
  import type { LearnedStatus } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  let { localPath, gameSlug }: { localPath: string; gameSlug: string } = $props();

  /** Rows drawn at once: a folder that was backed up whole before learn mode
   *  starts from everything it held, thousands of files in an install. */
  const SHOWN = 200;

  let status = $state<LearnedStatus | null>(null);
  let open = $state(false);
  let busy = $state<string | null>(null);

  async function load() {
    try {
      status = await api.learnedStatus(localPath, gameSlug);
    } catch (e) {
      console.warn("learned_status failed:", e);
      status = null;
    }
  }

  $effect(() => {
    void localPath;
    void gameSlug;
    void load();
  });

  function leaf(p: string): string {
    const parts = p.split(/[\\/]+/).filter(Boolean);
    return parts[parts.length - 1] ?? p;
  }

  async function choose(file: string, keep: boolean) {
    busy = file;
    try {
      await api.learnedChoose(localPath, file, keep);
      toastSuccess(
        $_(keep ? "learned.added" : "learned.dropped", { values: { file: leaf(file) } }),
      );
      await load();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      busy = null;
    }
  }

  async function addFile() {
    const picked = await openDialog({ defaultPath: localPath, directory: false, multiple: false });
    if (typeof picked === "string") await choose(picked, true);
  }
</script>

{#if status}
  {@const waiting = status.uploaded.length === 0}
  <!-- Console rows: what the folder sends, the list on demand, and the files
       taken out by hand with the way back for each. -->
  <div class="cx-row cx-learned">
    <div>
      <div class="rt">{$_("learned.title")}</div>
      <div class="rd" class:warnish={waiting}>
        {#if waiting}
          {$_("learned.waiting")}
        {:else}
          {$_("learned.summary", { values: { count: status.uploaded.length, total: status.total } })}
        {/if}
      </div>
    </div>
    <div class="rc">
      {#if !waiting}
        <button type="button" class="cx-btn muted" aria-expanded={open} onclick={() => (open = !open)}>
          {open ? $_("learned.hide") : $_("learned.show", { values: { count: status.uploaded.length } })}
        </button>
      {/if}
      <button type="button" class="cx-btn muted" onclick={addFile}><FilePlus2 size="1.05em" />{$_("learned.add")}</button>
    </div>
  </div>

  {#if open && !waiting}
    <div class="cx-learnlist">
      {#each status.uploaded.slice(0, SHOWN) as file (file)}
        <div class="f">
          <span class="mono">{file}</span>
          <button type="button" class="cx-chip" disabled={busy === file} onclick={() => choose(file, false)}
            ><X size="1em" />{$_("learned.remove")}</button
          >
        </div>
      {/each}
      {#if status.uploaded.length > SHOWN}
        <div class="more">{$_("learned.more", { values: { count: status.uploaded.length - SHOWN } })}</div>
      {/if}
    </div>
  {/if}

  {#if status.removed.length > 0}
    <div class="cx-grp">{$_("learned.removed_title")}</div>
    <div class="cx-learnlist">
      {#each status.removed as file (file)}
        <div class="f">
          <span class="mono">{file}</span>
          <button type="button" class="cx-chip" disabled={busy === file} onclick={() => choose(file, true)}
            ><Undo2 size="1em" />{$_("learned.restore")}</button
          >
        </div>
      {/each}
    </div>
  {/if}
{/if}
