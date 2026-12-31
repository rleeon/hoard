<script lang="ts">
  /**
   * What changes a game from its page in more than one press, each behind a
   * dialog: its name, a folder's name and number, taking a save away, and
   * hiding a detected or online game. The rules are the ones the old Library
   * and Panel had, with their copy:
   *
   * - The game's name is only what the user reads (`stores/gameNames.ts`); the slug,
   *   which ties detection, covers and the server row together, never changes.
   * - A folder's number is what pairs it with the same folder on the other
   *   machines, so it is picked from the numbers the game has, never typed. A
   *   number held only in the cloud is the other machine's copy of this folder,
   *   and moving onto it joins that row instead of renaming into a clash.
   * - Taking a save away from this machine keeps everything on the server;
   *   deleting it from the server has no way back and always asks twice.
   */
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { Cloud, HardDrive } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import type { TrackedSave } from "../../lib/api";
  import { refreshQuota } from "../../lib/stores/auth";
  import { customNames, setGameName } from "../../lib/stores/gameNames";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { prettifySlug } from "../../lib/utils/format";
  import { slotMap } from "../../lib/utils/slots";
  import Dialog from "../Dialog.svelte";
  import { hideForNow } from "./session";
  import type { ConsoleGame } from "./model";

  let {
    game: pageGame,
    name: pageName,
    onChanged,
  }: {
    game: ConsoleGame;
    name: string;
    onChanged: () => void;
  } = $props();

  type Open =
    | { kind: "name"; draft: string }
    | { kind: "slot"; save: TrackedSave; draft: string; n: number | null }
    | { kind: "remove"; saves: TrackedSave[]; step: "choose" | "confirm" }
    | { kind: "hide"; forGood: boolean };
  let open = $state<Open | null>(null);
  let busy = $state(false);

  // The game a dialog opened on, until it closes, whatever the page moves on
  // to. Read from the page, the question named one game and the answer deleted
  // another's versions (27-12-2026).
  let asked = $state.raw<{ game: ConsoleGame; name: string } | null>(null);
  const about = $derived(
    open && asked && asked.game.slug !== pageGame.slug ? asked : { game: pageGame, name: pageName },
  );
  const game = $derived(about.game);
  const name = $derived(about.name);
  function ask(what: Open): void {
    asked = { game: pageGame, name: pageName };
    open = what;
  }

  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);
  const rows = $derived([...game.saves, ...game.cloudOnly]);
  const close = () => {
    if (!busy) open = null;
  };

  async function run(work: () => Promise<void>): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      await work();
      open = null;
      onChanged();
    } catch (e) {
      toastError(errText(e));
    } finally {
      busy = false;
    }
  }

  // ---- the game's name

  export function renameGame(): void {
    // Only an existing override seeds the field: empty means the automatic
    // name again, and the placeholder shows what that is.
    ask({ kind: "name", draft: $customNames[game.slug] ?? "" });
  }

  function saveName() {
    if (open?.kind !== "name") return;
    const draft = open.draft;
    void run(async () => {
      await setGameName(game.slug, draft);
      toastSuccess($_("dashboard.rename_success"));
    });
  }

  // ---- a folder's name and number

  export function renameSlot(save: TrackedSave): void {
    // Only the name half is typed. Typing the number into the name is how
    // "2 - Mods" used to drop a folder out of slot 2 without a word.
    ask({ kind: "slot", save, draft: save.name ?? "", n: null });
  }

  type Choice = { n: number; kind: "self" | "here" | "cloud" | "free"; orphan: TrackedSave | null };
  const choices = $derived.by<Choice[]>(() => {
    if (open?.kind !== "slot" || open.save.slot === null) return [];
    const self = open.save.slot;
    return slotMap(rows).map((o) => ({
      n: o.n,
      kind: o.n === self ? "self" : o.kind,
      orphan: o.kind === "cloud" ? (o.orphan ?? null) : null,
    }));
  });

  function choiceText(c: Choice): string {
    if (c.kind === "here") return $_("library.slot_number_taken");
    if (c.kind === "cloud") return $_("library.slot_number_join");
    return "";
  }

  const slotLabel = (s: TrackedSave) =>
    s.slot === null
      ? s.label
      : s.slot === 1
        ? $_("library.slot_saves", { values: { n: s.slot } })
        : $_("library.slot_other", { values: { n: s.slot } });

  function saveSlot() {
    if (open?.kind !== "slot") return;
    const { save, draft, n } = open;
    const trimmed = draft.trim();
    const movingTo = n !== null && n !== save.slot ? n : null;
    if (trimmed === (save.name ?? "") && movingTo === null) {
      open = null;
      return;
    }
    const joining = movingTo === null ? null : (choices.find((c) => c.n === movingTo)?.orphan ?? null);
    void run(async () => {
      try {
        // Name first, number second, against the same row: renumbering rewrites
        // the label the name lives in.
        let updated =
          save.slot === null
            ? await api.renameSaveLabel(save.save_id, trimmed)
            : await api.setSaveSlotName(save.save_id, trimmed || null);
        if (joining) {
          // That number is this folder on another machine. Joining takes over
          // its row, where the shared history is, so this machine's own row
          // steps aside first.
          await api.untrackSave(save.save_id);
          await api.adoptSave({
            save_id: joining.save_id,
            game_slug: joining.game_slug,
            label: joining.label,
            local_path: save.local_path,
          });
          toastSuccess($_("library.now_linked", { values: { name } }));
          return;
        }
        if (movingTo !== null) updated = await api.renumberSaveSlot(save.save_id, movingTo);
        toastSuccess($_("library.rename_success", { values: { name: updated.name ?? slotLabel(updated) } }));
      } catch (e) {
        const taken = api.slotTaken(e);
        if (taken !== null) throw $_("library.renumber_taken", { values: { n: taken } });
        if (errText(e) === api.LABEL_COLLISION) throw $_("library.rename_error_conflict");
        throw e;
      }
    });
  }

  // ---- taking a save away

  const cloudOnly = (s: TrackedSave) => s.orphan || !s.local_path;
  const onServer = (s: TrackedSave) => s.cloud_version_num != null || s.total_size_bytes > 0;

  export function remove(save: TrackedSave): void {
    removeSome([save]);
  }

  /** Every folder of the game at once, from its Actions. The same two ways as
   *  one folder: off this machine, or off the server too. */
  export function removeGame(): void {
    removeSome(game.saves);
  }

  /** Straight to the server's question: every version of every folder. */
  export function deleteGameFromServer(): void {
    const there = game.saves.filter(onServer);
    if (there.length > 0) ask({ kind: "remove", saves: there, step: "confirm" });
  }

  function removeSome(saves: TrackedSave[]) {
    if (saves.length === 0) return;
    ask({ kind: "remove", saves, step: saves.every(cloudOnly) ? "confirm" : "choose" });
  }

  function fromMachine() {
    if (open?.kind !== "remove") return;
    const here = open.saves.filter((s) => !cloudOnly(s));
    void run(async () => {
      for (const s of here) await api.untrackSave(s.save_id);
      toastSuccess($_("library.untracked_toast", { values: { name } }));
    });
  }

  function fromServer() {
    if (open?.kind !== "remove") return;
    const { saves } = open;
    void run(async () => {
      for (const s of saves) await api.deleteSaveCompletely(s.save_id);
      toastSuccess($_("library.deleted_toast", { values: { name } }));
      refreshQuota().catch(() => {});
    });
  }

  // ---- hiding a detected or online game

  /** For the rest of this session only, or never detected again. A game with a
   *  folder here only has the second: it shows for its folder, not for the
   *  detection, and the ignore list is what also stops tracking it. So does an
   *  online game, which shows for its hours. */
  const forNowPossible = $derived(game.kind === "detected");
  const trackedHere = $derived(game.kind === "tracked" ? game.saves.filter((s) => !s.orphan).length : 0);

  export function hide(): void {
    ask({ kind: "hide", forGood: !forNowPossible });
  }

  function confirmHide() {
    if (open?.kind !== "hide") return;
    if (!open.forGood) {
      hideForNow(game.slug);
      open = null;
      return;
    }
    void run(async () => {
      const untracked = await api.ignoreDetectedGame(game.slug);
      toastSuccess(
        untracked > 0
          ? $_("library.ignored_untracked_toast", { values: { count: untracked } })
          : $_("library.ignored_toast"),
      );
    });
  }
</script>

<Dialog open={open?.kind === "name"} title={$_("dashboard.rename_modal_title")} dismissible={!busy} onClose={close}>
  {#if open?.kind === "name"}
    {@const o = open}
    <p>{$_("dashboard.rename_modal_body")}</p>
    <input
      class="cx-input"
      type="text"
      spellcheck="false"
      autocomplete="off"
      data-nav-start
      placeholder={game.catalogName ?? prettifySlug(game.slug)}
      disabled={busy}
      bind:value={o.draft}
      onkeydown={(e) => e.key === "Enter" && saveName()}
    />
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn" disabled={busy} onclick={saveName}>{$_("common.save")}</button>
  {/snippet}
</Dialog>

<Dialog
  open={open?.kind === "slot"}
  title={$_("library.rename_modal_title", { values: { name } })}
  dismissible={!busy}
  onClose={close}
>
  {#if open?.kind === "slot"}
    {@const o = open}
    <p>{$_("library.rename_modal_body")}</p>
    <input
      class="cx-input"
      type="text"
      spellcheck="false"
      autocomplete="off"
      data-nav-start
      placeholder={$_("library.rename_placeholder")}
      disabled={busy}
      bind:value={o.draft}
      onkeydown={(e) => e.key === "Enter" && saveSlot()}
    />
    {#if choices.length > 1}
      <div class="cx-grp">{$_("library.slot_number_label")}</div>
      {#each choices as c (c.n)}
        <button
          type="button"
          class="cx-choice"
          aria-pressed={(o.n ?? o.save.slot) === c.n}
          disabled={busy || c.kind === "here"}
          onclick={() => (o.n = c.n)}
        >
          <span class="n">{c.n}</span>
          <span class="rd">{choiceText(c)}</span>
        </button>
      {/each}
      <p class="note">{$_("library.rename_keeps_number")}</p>
    {/if}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn" disabled={busy} onclick={saveSlot}>{$_("library.rename_confirm")}</button>
  {/snippet}
</Dialog>

<Dialog
  open={open?.kind === "remove" && open.step === "choose"}
  title={$_("dashboard.delete_choose_title")}
  dismissible={!busy}
  onClose={close}
>
  {#if open?.kind === "remove"}
    {@const o = open}
    {@const here = o.saves.filter((s) => !cloudOnly(s))}
    {#if here.length === 1}
      <p class="mono">{name} · <PathLink path={here[0].local_path} /></p>
    {:else}
      <p class="mono">{name}</p>
      {#each here as s (s.save_id)}<p class="mono"><PathLink path={s.local_path} /></p>{/each}
    {/if}
    <button type="button" class="cx-choice" data-nav-danger disabled={busy} onclick={fromMachine}>
      <HardDrive class="ico" size="1.3em" aria-hidden="true" />
      <div class="side">
        <div class="rt">{$_("dashboard.delete_machine")}</div>
        <div class="rd">{$_("dashboard.delete_machine_body")}</div>
      </div>
    </button>
    {#if o.saves.some(onServer)}
      <button type="button" class="cx-choice" data-nav-danger disabled={busy} onclick={() => (o.step = "confirm")}>
        <Cloud class="ico" size="1.3em" aria-hidden="true" />
        <div class="side">
          <div class="rt">{$_("dashboard.delete_server")}</div>
          <div class="rd">{$_("dashboard.delete_server_choice_body")}</div>
        </div>
      </button>
    {/if}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
  {/snippet}
</Dialog>

<Dialog
  open={open?.kind === "remove" && open.step === "confirm"}
  title={$_("dashboard.delete_server_title", { values: { name } })}
  dismissible={!busy}
  onClose={close}
>
  {#if open?.kind === "remove"}
    <p>{$_("dashboard.delete_server_body", { values: { name } })}</p>
    {#if open.saves.some((s) => !cloudOnly(s))}
      <p class="note">{$_("dashboard.delete_server_note_tracked")}</p>
    {/if}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn danger" data-nav-danger disabled={busy} onclick={fromServer}
      >{$_("dashboard.delete_server_action")}</button
    >
  {/snippet}
</Dialog>

<Dialog open={open?.kind === "hide"} title={$_("library.ignore_title", { values: { name } })} dismissible={!busy} onClose={close}>
  {#if open?.kind === "hide"}
    {@const o = open}
    {#if forNowPossible}
      <p>{$_("library.ignore_body", { values: { name } })}</p>
      <div class="cx-row">
        <div><div class="rt">{$_("library.ignore_blacklist_check")}</div></div>
        <div class="rc">
          <button
            type="button"
            class="cx-sw"
            role="switch"
            aria-checked={o.forGood}
            aria-label={$_("library.ignore_blacklist_check")}
            disabled={busy}
            onclick={() => (o.forGood = !o.forGood)}
          ></button>
        </div>
      </div>
    {:else if game.kind === "played"}
      <p>{$_("library.ignore_body_played", { values: { name } })}</p>
    {:else}
      <p>{$_("library.ignore_body_tracked", { values: { name } })}</p>
    {/if}
    {#if o.forGood && trackedHere > 0}
      <p class="note">{$_("library.ignore_blacklist_untracks", { values: { count: trackedHere } })}</p>
    {/if}
    {#if o.forGood}
      <p class="note">{$_("library.ignore_where")}</p>
    {/if}
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn danger" data-nav-danger disabled={busy} onclick={confirmHide}
      >{$_("library.ignore_confirm")}</button
    >
  {/snippet}
</Dialog>
