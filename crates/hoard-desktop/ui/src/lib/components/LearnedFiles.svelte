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
  import { FileCheck2, FilePlus2, Undo2, X } from "@lucide/svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";

  import Button from "./Button.svelte";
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
  <div
    data-nav-layer
    tabindex="-1"
    class="mt-4 rounded-lg border p-3 {waiting
      ? 'border-amber-500/30 bg-amber-500/[0.07]'
      : 'border-white/[0.08] bg-layer-2'}"
  >
    <div class="flex items-start gap-2">
      <FileCheck2
        size={16}
        class="mt-0.5 shrink-0 {waiting ? 'text-amber-400' : 'text-emerald-400'}"
      />
      <div class="min-w-0 flex-1">
        <p class="text-sm font-medium {waiting ? 'text-amber-200' : 'text-zinc-100'}">
          {$_("learned.title")}
        </p>
        <p class="mt-0.5 text-xs {waiting ? 'text-amber-200/80' : 'text-zinc-400'}">
          {#if waiting}
            {$_("learned.waiting")}
          {:else}
            {$_("learned.summary", {
              values: { count: status.uploaded.length, total: status.total },
            })}
          {/if}
        </p>
        <div class="mt-2 flex flex-wrap items-center gap-2">
          {#if !waiting}
            <Button variant="ghost" onclick={() => (open = !open)}>
              {open
                ? $_("learned.hide")
                : $_("learned.show", { values: { count: status.uploaded.length } })}
            </Button>
          {/if}
          <Button variant="ghost" onclick={addFile}>
            <FilePlus2 size={13} data-anim="pop" />
            {$_("learned.add")}
          </Button>
        </div>

        {#if open && !waiting}
          <ul class="mt-2 max-h-72 divide-y divide-white/[0.06] overflow-y-auto rounded-md border border-white/[0.06]">
            {#each status.uploaded.slice(0, SHOWN) as file (file)}
              <li class="flex items-center justify-between gap-3 px-2.5 py-1.5">
                <span class="truncate font-mono text-xs text-zinc-300" title={file}>{file}</span>
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-zinc-400 hover:text-red-300 disabled:opacity-50"
                  disabled={busy === file}
                  onclick={() => choose(file, false)}
                >
                  <X size={12} />
                  {$_("learned.remove")}
                </button>
              </li>
            {/each}
          </ul>
          {#if status.uploaded.length > SHOWN}
            <p class="mt-1 text-[11px] text-zinc-500">
              {$_("learned.more", { values: { count: status.uploaded.length - SHOWN } })}
            </p>
          {/if}
        {/if}

        {#if status.removed.length > 0}
          <p class="mt-3 text-xs font-medium text-zinc-400">{$_("learned.removed_title")}</p>
          <ul class="mt-1 space-y-1">
            {#each status.removed as file (file)}
              <li class="flex items-center justify-between gap-3">
                <span class="truncate font-mono text-xs text-zinc-500" title={file}>{file}</span>
                <button
                  type="button"
                  class="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-zinc-400 hover:text-emerald-300 disabled:opacity-50"
                  disabled={busy === file}
                  onclick={() => choose(file, true)}
                >
                  <Undo2 size={12} />
                  {$_("learned.restore")}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    </div>
  </div>
{/if}
