<script lang="ts">
  /**
   * Adding folders to a game from its page, and the questions that come with
   * it. Two different things share the word:
   *
   * - **Another folder of the game** (`add`): a numbered slot, synced like the
   *   first and paired with the same number on the other machines. The number
   *   is asked once the game has a slot taken (`lib/utils/slots.ts`), and an
   *   add that lands on a slot holding another folder asks whether the folder
   *   moved or is a new one.
   * - **A second folder of one save** (`addMirror`): the same save written by
   *   another program on this machine, kept equal to the first by the service
   *   (`stores/mirrors.svelte.ts`).
   */
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import PathText from "../../lib/components/PathText.svelte";
  import * as api from "../../lib/api";
  import type { TrackedSave } from "../../lib/api";
  import {
    addMirror,
    askAddMirror,
    closeMirrorDialog,
    keepMirror,
    mirrorDialog,
    removeMirror,
    type MirrorKeep,
  } from "../../lib/stores/mirrors.svelte";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { fmtDateTime } from "../../lib/utils/format";
  import { asksForSlot, nextFreeSlot, slotMap, type SlotOption } from "../../lib/utils/slots";
  import Dialog from "../Dialog.svelte";
  import type { ConsoleGame } from "./model";

  let {
    game,
    name,
    onChanged,
  }: {
    game: ConsoleGame;
    name: string;
    onChanged: () => void;
  } = $props();

  type Ask =
    | { kind: "slot"; path: string; opts: SlotOption[]; sel: number }
    | { kind: "clash"; path: string; slot: number; busy: api.SlotOccupied };
  let ask = $state<Ask | null>(null);
  let busy = $state(false);

  const rows = $derived([...game.saves, ...game.cloudOnly]);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  async function run(work: () => Promise<unknown>, done?: string): Promise<boolean> {
    busy = true;
    try {
      await work();
      if (done) toastSuccess(done);
      onChanged();
      return true;
    } catch (e) {
      toastError(errText(e));
      return false;
    } finally {
      busy = false;
    }
  }

  /** The system's folder picker, opened on the game's first folder. */
  export async function pick(title: string): Promise<string | null> {
    const picked = await openDialog({
      directory: true,
      multiple: false,
      title,
      defaultPath: game.saves.find((s) => !s.orphan && s.local_path)?.local_path || undefined,
    });
    return typeof picked === "string" && picked.length > 0 ? picked : null;
  }

  /** Adds `path` as a folder of the game, asking what has to be asked. */
  export async function add(path: string): Promise<void> {
    const here = game.saves.filter((s) => !s.orphan && s.local_path);
    // Nothing of the game on this machine yet and the cloud has it: this
    // machine joins that save rather than starting a second one beside it.
    if (here.length === 0 && game.cloudOnly.length > 0) {
      const main = game.cloudOnly.find((t) => t.label === "main") ?? game.cloudOnly[0];
      await adopt(main, path);
      return;
    }
    if (!asksForSlot(rows)) {
      await track(path, 1);
      return;
    }
    ask = { kind: "slot", path, opts: slotMap(rows), sel: nextFreeSlot(rows) };
  }

  async function adopt(row: TrackedSave, path: string) {
    await run(
      () => api.adoptSave({ save_id: row.save_id, game_slug: row.game_slug, label: row.label, local_path: path }),
      $_("library.now_linked", { values: { name } }),
    );
  }

  async function track(path: string, slot: number, repoint = false) {
    busy = true;
    try {
      await api.addGameToTracking({
        game_slug: game.slug,
        local_path: path,
        slot,
        repoint,
        display_name: game.detected?.display_name ?? game.catalogName ?? undefined,
        steam_app_id: game.steamAppId,
      });
      toastSuccess($_("library.now_tracking", { values: { name } }));
      onChanged();
    } catch (e) {
      // The slot already holds another folder: whether it moved or is a new one
      // is the user's to say. Overwriting in silence left a game backing up the
      // new folder and the real one out of sync, with no warning (aug-2026).
      const clash = api.slotOccupied(e);
      if (clash) ask = { kind: "clash", path, slot, busy: clash };
      else toastError(errText(e));
    } finally {
      busy = false;
    }
  }

  async function confirmSlot() {
    if (ask?.kind !== "slot") return;
    const { path, opts, sel } = ask;
    ask = null;
    const opt = opts.find((o) => o.n === sel);
    // Joining a number that exists in the cloud is adopting its row: that is how
    // the two machines share one history.
    if (opt?.kind === "cloud" && opt.orphan) await adopt(opt.orphan, path);
    else await track(path, sel);
  }

  async function resolveClash(moved: boolean) {
    if (ask?.kind !== "clash") return;
    const { path, slot, busy: clash } = ask;
    ask = null;
    if (moved) await track(path, slot, true);
    else await track(path, clash.free_slot);
  }

  function slotText(o: SlotOption): string {
    if (o.kind === "here") return $_("library.slot_pick_here", { values: { path: o.path ?? "" } });
    if (o.kind === "cloud") return $_("library.slot_pick_cloud");
    return $_("library.slot_pick_free");
  }

  // ---- second folders of one save
  const mirror = $derived(mirrorDialog());

  export async function addMirrorTo(save: TrackedSave): Promise<void> {
    await askAddMirror(save, $_("second_folder.pick_title"));
  }

  async function runMirror(work: () => Promise<void>, done?: string) {
    busy = true;
    try {
      await work();
      if (done) toastSuccess(done);
      closeMirrorDialog();
    } catch (e) {
      toastError(errText(e));
    } finally {
      busy = false;
    }
  }

  function keep(side: MirrorKeep) {
    if (mirror?.kind !== "resolve") return;
    const { save, folder } = mirror;
    void runMirror(() => keepMirror(save.save_id, folder.path, side));
  }
</script>

<Dialog
  open={ask?.kind === "slot"}
  title={$_("library.slot_pick_title")}
  dismissible={!busy}
  onClose={() => (ask = null)}
>
  {#if ask?.kind === "slot"}
    {@const a = ask}
    <p><PathText text={$_("library.slot_pick_body", { values: { path: a.path, name } })} paths={[a.path]} /></p>
    {#each a.opts as o (o.n)}
      <button type="button" class="cx-choice" aria-pressed={a.sel === o.n} onclick={() => (a.sel = o.n)}>
        <span class="n">{o.n}</span>
        <span class="rd"><PathText text={slotText(o)} paths={[o.kind === "here" ? o.path : null]} nested /></span>
      </button>
    {/each}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={() => (ask = null)}
      >{$_("common.cancel")}</button
    >
    <button type="button" class="cx-btn" disabled={busy} onclick={confirmSlot}>{$_("console.add_folder_confirm")}</button>
  {/snippet}
</Dialog>

<Dialog
  open={ask?.kind === "clash"}
  title={$_("library.slot_clash_title")}
  dismissible={!busy}
  onClose={() => (ask = null)}
>
  {#if ask?.kind === "clash"}
    <p>
      <PathText
        text={$_("library.slot_clash_body", {
          values: { current: ask.busy.current_path, chosen: ask.path, name },
        })}
        paths={[ask.busy.current_path, ask.path]}
      />
    </p>
  {/if}
  {#snippet actions()}
    {#if ask?.kind === "clash"}
      <button type="button" class="cx-btn muted" disabled={busy} onclick={() => resolveClash(true)}
        >{$_("library.slot_clash_move")}</button
      >
      <button type="button" class="cx-btn" disabled={busy} onclick={() => resolveClash(false)}
        >{$_("library.slot_clash_add", { values: { n: ask.busy.free_slot } })}</button
      >
    {/if}
  {/snippet}
</Dialog>

<Dialog
  open={mirror?.kind === "add"}
  title={$_("second_folder.add_modal_title")}
  dismissible={!busy}
  onClose={closeMirrorDialog}
>
  {#if mirror?.kind === "add"}
    <p>{$_("second_folder.add_body")}</p>
    <p class="mono"><PathLink path={mirror.save.local_path} /></p>
    <p class="mono"><PathLink path={mirror.path} /></p>
    <p class="note">{$_("second_folder.add_note")}</p>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={closeMirrorDialog}
      >{$_("common.cancel")}</button
    >
    <button
      type="button"
      class="cx-btn"
      disabled={busy}
      onclick={() => {
        if (mirror?.kind !== "add") return;
        const { save, path } = mirror;
        void runMirror(() => addMirror(save.save_id, path), $_("second_folder.added_toast"));
      }}>{$_("second_folder.add_confirm")}</button
    >
  {/snippet}
</Dialog>

<Dialog
  open={mirror?.kind === "remove"}
  title={$_("second_folder.remove_modal_title")}
  dismissible={!busy}
  onClose={closeMirrorDialog}
>
  {#if mirror?.kind === "remove"}
    <p class="mono"><PathLink path={mirror.folder.path} /></p>
    <p>{$_("second_folder.remove_body")}</p>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={closeMirrorDialog}
      >{$_("common.cancel")}</button
    >
    <button
      type="button"
      class="cx-btn danger"
      disabled={busy}
      onclick={() => {
        if (mirror?.kind !== "remove") return;
        const { save, folder } = mirror;
        void runMirror(() => removeMirror(save.save_id, folder.path), $_("second_folder.removed_toast"));
      }}>{$_("second_folder.remove_confirm")}</button
    >
  {/snippet}
</Dialog>

<Dialog
  open={mirror?.kind === "resolve"}
  title={$_("second_folder.resolve_title")}
  dismissible={!busy}
  onClose={closeMirrorDialog}
  wide
>
  {#if mirror?.kind === "resolve"}
    {@const m = mirror}
    {@const sides = m.folder.sides}
    <p>{$_("second_folder.resolve_body")}</p>
    {#each [{ side: "primary" as const, path: m.save.local_path, files: sides?.primary_files, newest: sides?.primary_newest }, { side: "mirror" as const, path: m.folder.path, files: sides?.mirror_files, newest: sides?.mirror_newest }] as row (row.side)}
      <button type="button" class="cx-choice" disabled={busy} onclick={() => keep(row.side)}>
        <span class="side">
          <span class="rt">
            {$_(row.side === "primary" ? "second_folder.side_primary" : "second_folder.side_mirror")}
          </span>
          <span class="rd mono"><PathLink path={row.path} nested /></span>
          {#if row.files !== undefined}
            <span class="rd">
              {$_("second_folder.side_files", { values: { count: row.files } })}{#if row.newest}&nbsp;·
                {$_("second_folder.side_newest", { values: { date: $fmtDateTime(row.newest) } })}{/if}
            </span>
          {/if}
        </span>
        <span class="cx-btn go">{$_("second_folder.keep_this")}</span>
      </button>
    {/each}
    <p class="note">{$_("second_folder.resolve_note")}</p>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={closeMirrorDialog}
      >{$_("common.cancel")}</button
    >
  {/snippet}
</Dialog>
