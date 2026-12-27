<script lang="ts">
  /**
   * Several games picked with the box on their covers (`Tile.svelte`): a bar
   * over the open game's page with how many there are, and the same two ways of
   * taking a game away its own page has (`Manage.svelte`), for all of them at
   * once. Off this machine keeps the cloud's versions; off the cloud has no way
   * back and is asked twice, with how much goes. A game with no save, online or
   * only detected, has the one way its page has: the ignored list.
   */
  import { Cloud, HardDrive, Trash2, X } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import type { TrackedSave } from "../../lib/api";
  import { refreshQuota } from "../../lib/stores/auth";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { formatBytes } from "../../lib/utils/format";
  import Dialog from "../Dialog.svelte";
  import type { ConsoleGame } from "./model";

  let {
    games,
    nameOf,
    versionCounts,
    onAll,
    onClear,
    onBack,
    onRemoved,
  }: {
    games: ConsoleGame[];
    nameOf: (g: ConsoleGame) => string;
    versionCounts: Record<string, number>;
    onAll: () => void;
    onClear: () => void;
    /** Let go of with B or Escape, which can be taken back. */
    onBack: () => void;
    /** The games that went, so a failed one stays picked. */
    onRemoved: (slugs: string[]) => void;
  } = $props();

  let step = $state<null | "choose" | "confirm" | "plain">(null);
  let done = $state<number | null>(null);
  const busy = $derived(done !== null);
  const n = $derived(games.length);

  const isHere = (s: TrackedSave) => !s.orphan && !!s.local_path;
  const onServer = (s: TrackedSave) => s.cloud_version_num != null || s.total_size_bytes > 0;
  const here = $derived(games.filter((g) => g.saves.some(isHere)));
  const there = $derived(games.filter((g) => g.saves.some(onServer)));
  const plain = $derived(games.filter((g) => g.saves.length === 0));
  const cloudRows = $derived(there.flatMap((g) => g.saves).filter(onServer));
  const versions = $derived(
    cloudRows.reduce((sum, s) => sum + (versionCounts[s.save_id] ?? s.cloud_version_num ?? 0), 0),
  );
  const bytes = $derived(cloudRows.reduce((sum, s) => sum + s.total_size_bytes, 0));

  const NAMED = 4;
  const listNames = (list: ConsoleGame[]) =>
    list.slice(0, NAMED).map(nameOf).join(" · ") +
    (list.length > NAMED ? ` · ${$_("many.more", { values: { n: list.length - NAMED } })}` : "");
  const names = $derived(listNames(games));
  const cloudNames = $derived(listNames(there));
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);
  const close = () => {
    if (!busy) step = null;
  };

  /** One game after another: one that fails is told about and the rest go on. */
  async function each(
    list: ConsoleGame[],
    work: (g: ConsoleGame) => Promise<void>,
    said: (n: number) => string,
  ): Promise<void> {
    if (busy) return;
    const gone: string[] = [];
    let failed: { name: string; why: string } | null = null;
    done = 0;
    for (const g of list) {
      try {
        await work(g);
        gone.push(g.slug);
      } catch (e) {
        failed ??= { name: nameOf(g), why: errText(e) };
      }
      done += 1;
    }
    done = null;
    step = null;
    if (gone.length > 0) toastSuccess(said(gone.length));
    if (failed) {
      toastError($_("many.failed", { values: { n: list.length - gone.length, name: failed.name, why: failed.why } }));
    }
    onRemoved(gone);
  }

  function fromMachine() {
    const said = plain.length > 0 ? "many.removed_toast" : "many.untracked_toast";
    void each(
      [...here, ...plain],
      async (g) => {
        if (g.saves.length === 0) await api.ignoreDetectedGame(g.slug);
        for (const s of g.saves.filter(isHere)) await api.untrackSave(s.save_id);
      },
      (count) => $_(said, { values: { n: count } }),
    );
  }

  function ask() {
    if (plain.length === n) step = "plain";
    else step = here.length + plain.length > 0 ? "choose" : "confirm";
  }

  function fromCloud() {
    void each(
      there,
      async (g) => {
        for (const s of g.saves.filter(onServer)) await api.deleteSaveCompletely(s.save_id);
      },
      (count) => $_("many.deleted_toast", { values: { n: count } }),
    ).then(() => refreshQuota().catch(() => {}));
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented || step !== null) return;
    const at = e.target as HTMLElement | null;
    if (at?.closest?.('[role="dialog"], [data-nav-popup], input, textarea')) return;
    e.preventDefault();
    e.stopPropagation();
    onBack();
  }
</script>

<!-- Capture: before the page's own Escape, which goes back to the cover. -->
<svelte:window onkeydowncapture={onKey} />

<div class="cx-picked" role="toolbar" aria-label={$_("many.picked", { values: { n } })}>
  <b aria-live="polite">{$_("many.picked", { values: { n } })}</b>
  <button type="button" class="cx-btn danger" data-nav-danger onclick={ask}
    ><Trash2 size="1.05em" />{$_("many.remove")}</button
  >
  <button type="button" class="cx-btn muted" onclick={onAll}>{$_("many.all")}</button>
  <button type="button" class="cx-ico" aria-label={$_("many.clear")} data-tip={$_("many.clear")} onclick={onClear}
    ><X size="1.1em" /></button
  >
</div>

<Dialog
  open={step === "choose"}
  title={$_("many.choose_title", { values: { n } })}
  dismissible={!busy}
  onClose={close}
>
  <p>{names}</p>
  <button type="button" class="cx-choice" data-nav-danger disabled={busy} onclick={fromMachine}>
    <HardDrive class="ico" size="1.3em" aria-hidden="true" />
    <div class="side">
      <div class="rt">{$_("dashboard.delete_machine")}</div>
      <div class="rd">
        {here.length > 0 ? $_("many.machine_body") : $_("many.plain_body", { values: { n: plain.length } })}
      </div>
    </div>
    {#if busy}<span class="cx-size"
        >{$_("many.progress", { values: { done, total: here.length + plain.length } })}</span
      >{/if}
  </button>
  {#if there.length > 0}
    <button type="button" class="cx-choice" data-nav-danger disabled={busy} onclick={() => (step = "confirm")}>
      <Cloud class="ico" size="1.3em" aria-hidden="true" />
      <div class="side">
        <div class="rt">{$_("dashboard.delete_server")}</div>
        <div class="rd">{$_("dashboard.delete_server_choice_body")}</div>
      </div>
    </button>
  {/if}
  {#if plain.length > 0}
    <p class="note">{$_("many.plain_note", { values: { n: plain.length } })}</p>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
  {/snippet}
</Dialog>

<Dialog open={step === "plain"} title={$_("many.plain_title", { values: { n } })} dismissible={!busy} onClose={close}>
  <p>{names}</p>
  <p>{$_("many.plain_body", { values: { n } })}</p>
  <p class="note">{$_("library.ignore_where")}</p>
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn danger" data-nav-danger disabled={busy} onclick={fromMachine}
      >{busy ? $_("many.progress", { values: { done, total: n } }) : $_("library.ignore_confirm")}</button
    >
  {/snippet}
</Dialog>

<Dialog
  open={step === "confirm"}
  title={$_("many.confirm_title", { values: { n: there.length } })}
  dismissible={!busy}
  onClose={close}
>
  <p>{cloudNames}</p>
  <p>{$_("many.confirm_body", { values: { n: versions, size: formatBytes(bytes) } })}</p>
  {#if there.some((g) => g.saves.some(isHere))}
    <p class="note">{$_("many.confirm_note")}</p>
  {/if}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" disabled={busy} onclick={close}>{$_("common.cancel")}</button>
    <button type="button" class="cx-btn danger" data-nav-danger disabled={busy} onclick={fromCloud}
      >{busy
        ? $_("many.progress", { values: { done, total: there.length } })
        : $_("many.confirm_action", { values: { n: there.length } })}</button
    >
  {/snippet}
</Dialog>
