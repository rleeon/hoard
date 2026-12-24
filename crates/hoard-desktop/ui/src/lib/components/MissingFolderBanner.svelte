<script lang="ts">
  /**
   * "The save folder no longer exists."
   *
   * An update that moves a folder used to leave the saves tracked in it quiet:
   * nothing to back up, and nothing on screen. One card for the folder, however
   * many games had their save in it, and the way out for all of them at once:
   * where detection finds them now, or the folder the user says.
   */
  import { FolderSearch, FolderX, ArrowRight } from "@lucide/svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";

  import { gameName } from "../stores/gameNames";
  import { dismiss, isDismissed } from "../stores/dismissedWarnings.svelte";
  import Button from "./Button.svelte";
  import { glow } from "../actions/glow";
  import * as api from "../api";
  import type { MissingFolder } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  type Props = {
    warnings: MissingFolder[];
    onFixed?: () => void;
    /** How many are on screen, for the tray's count. */
    shown?: number;
  };

  let { warnings, onFixed, shown = $bindable(0) }: Props = $props();

  let busy = $state<string | null>(null);

  // A save already pointed at its new folder is dismissed by its own id: the report
  // is the last scan's, and still counts it as lost.
  const visible = $derived(
    warnings
      .filter((w) => !isDismissed("missing", w.folder))
      .map((w) => ({
        ...w,
        saves: w.saves.filter((s) => !isDismissed("missing", s.save_id)),
      }))
      .filter((w) => w.saves.length > 0),
  );
  $effect(() => {
    shown = visible.length;
  });

  const NAMES = 3;

  function names(w: MissingFolder): { names: string; rest: number } {
    const all = [...new Set(w.saves.map((s) => $gameName(s.game_slug)))];
    return {
      names: all.slice(0, NAMES).join(", "),
      rest: Math.max(0, all.length - NAMES),
    };
  }

  const found = (w: MissingFolder) => w.saves.filter((s) => s.suggested_path);

  /** Points each save at its new path. The card goes once none of them is left
   *  behind. */
  async function repoint(w: MissingFolder, to: { save_id: string; path: string }[]) {
    busy = w.folder;
    const moved: string[] = [];
    let reason = "";
    for (const { save_id, path } of to) {
      try {
        await api.setSaveLocalPath(save_id, path);
        moved.push(save_id);
      } catch (e) {
        reason ||= typeof e === "string" ? e : (e as Error).message;
      }
    }
    busy = null;
    if (reason) toastError(reason);
    if (moved.length === 0) return;
    toastSuccess($_("missing.moved", { values: { count: moved.length } }));
    for (const save_id of moved) dismiss("missing", save_id);
    onFixed?.();
  }

  function useFound(w: MissingFolder) {
    return repoint(
      w,
      found(w).map((s) => ({ save_id: s.save_id, path: s.suggested_path! })),
    );
  }

  async function pick(w: MissingFolder) {
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: $_("missing.pick"),
      });
      if (typeof picked !== "string" || picked.length === 0) return;
      // A game that is its files in a shared folder keeps its name in the new
      // one: the engine takes the folder and looks for them in it.
      await repoint(
        w,
        w.saves.map((s) => ({ save_id: s.save_id, path: picked })),
      );
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }
</script>

{#each visible as w (w.folder)}
  <div
    use:glow
    class="glow tray-card mb-2 flex items-start gap-2.5 rounded-md border border-amber-500/25 bg-amber-500/[0.08] px-3.5 py-2.5 text-[13px] text-amber-200 last:mb-0 hover:-translate-y-0.5 hover:border-amber-500/55 hover:bg-amber-500/[0.15] hover:shadow-[0_10px_26px_-14px_rgb(245_158_11/0.55)]"
  >
    <FolderX size={15} class="mt-0.5 shrink-0 text-amber-400" data-anim="pop" />
    <div class="min-w-0 flex-1">
      <p class="font-medium">{$_("missing.title", { values: names(w) })}</p>
      <p class="mt-1 text-amber-200/80">{$_("missing.body")}</p>
      <p class="mt-2 break-all font-mono text-[11px] text-amber-200/50">
        {w.folder}{#if w.saves.length === 1 && w.saves[0].suggested_path}&nbsp;→ {w
            .saves[0].suggested_path}{/if}
      </p>
      <div class="mt-1.5 flex flex-wrap items-center gap-2">
        {#if found(w).length > 0}
          <Button
            variant="ghost"
            onclick={() => useFound(w)}
            loading={busy === w.folder}
          >
            <ArrowRight size={13} data-anim="pop" />
            {$_("missing.use_found")}
          </Button>
        {/if}
        <Button
          variant="ghost"
          onclick={() => pick(w)}
          disabled={busy === w.folder}
        >
          <FolderSearch size={13} data-anim="pop" />
          {$_("missing.pick")}
        </Button>
        <Button variant="ghost" onclick={() => dismiss("missing", w.folder)}>
          {$_("folderkind.dismiss")}
        </Button>
      </div>
    </div>
  </div>
{/each}
