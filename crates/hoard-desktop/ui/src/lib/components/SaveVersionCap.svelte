<script lang="ts">
  /**
   * One save's own cap on automatic versions (Hoard One). Saves added since
   * the cap exists start at 10, older ones have none, and the user can lift
   * it or pick another number. The account's cap applies as well and the
   * stricter one wins, so it is mentioned when it is the one holding.
   *
   * Renders nothing when the server has no caps per save: self-hosted, or a
   * Hoard One older than the feature.
   *
   * A console row with ‹ and › like the account's caps (`VersionCaps`): a step
   * is applied once the presses stop, and one that would delete versions asks
   * first.
   */
  import { AlertTriangle, ChevronLeft, ChevronRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import Button from "./Button.svelte";
  import Modal from "./Modal.svelte";
  import * as api from "../api";
  import type { SaveVersionCap } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  let { saveId, onPruned }: { saveId: string; onPruned?: () => void } = $props();

  const STEPS: (number | null)[] = [5, 10, 20, 50, 100, null];

  let cap = $state<SaveVersionCap | null>(null);
  /** What the row shows while the presses go on, before it is applied. */
  let shown = $state<number | null | undefined>(undefined);
  let pending: ReturnType<typeof setTimeout> | null = null;
  let saving = $state(false);
  let confirmPrune = $state<{ cap: number; count: number } | null>(null);

  $effect(() => {
    const id = saveId;
    cap = null;
    shown = undefined;
    if (!id) return;
    api
      .getSaveVersionCap(id)
      .then((c) => {
        if (id === saveId) {
          cap = c;
          shown = c?.max_versions;
        }
      })
      .catch(() => {});
  });

  /** The list to step through, with the current value in it even when it is
   *  one nobody would pick from here (37, typed in the old row). */
  function stepsFor(v: number | null): (number | null)[] {
    if (STEPS.includes(v)) return STEPS;
    return [
      ...STEPS.filter((s) => s !== null && v !== null && s < v),
      v,
      ...STEPS.filter((s) => s === null || (v !== null && s > v)),
    ];
  }

  function step(dir: 1 | -1) {
    if (shown === undefined || saving) return;
    const list = stepsFor(shown);
    const next = list[Math.min(list.length - 1, Math.max(0, list.indexOf(shown) + dir))];
    if (next === shown) return;
    shown = next;
    if (pending) clearTimeout(pending);
    pending = setTimeout(() => {
      pending = null;
      if (next !== cap?.max_versions) void apply(next);
    }, 700);
  }

  const show = (v: number | null | undefined) =>
    v === undefined ? "…" : v === null ? $_("console.unlimited") : String(v);

  const accountHolds = $derived(
    cap?.account_max_versions != null &&
      (cap.max_versions == null || cap.account_max_versions < cap.max_versions),
  );

  function fail(e: unknown) {
    toastError(typeof e === "string" ? e : (e as Error).message);
  }

  async function apply(next: number | null) {
    if (next != null && (!Number.isInteger(next) || next < 1 || next > 10000)) {
      toastError($_("history.cap_invalid"));
      return;
    }
    saving = true;
    try {
      if (next != null) {
        // Dry run first: a lower cap deletes versions, and that is asked
        // before it happens. Lifting it never deletes anything.
        const preview = await api.setSaveVersionCap(saveId, next, true);
        if (preview.pruned > 0) {
          confirmPrune = { cap: next, count: preview.pruned };
          return;
        }
      }
      await commit(next);
    } catch (e) {
      shown = cap?.max_versions;
      fail(e);
    } finally {
      saving = false;
    }
  }

  async function commit(next: number | null) {
    cap = await api.setSaveVersionCap(saveId, next, false);
    shown = cap.max_versions;
    confirmPrune = null;
    toastSuccess($_("history.cap_saved"));
    if (cap.pruned > 0) onPruned?.();
  }

  async function confirmAndApply() {
    if (!confirmPrune) return;
    saving = true;
    try {
      await commit(confirmPrune.cap);
    } catch (e) {
      fail(e);
    } finally {
      saving = false;
    }
  }
</script>

{#if cap}
  <div class="cx-row" data-tip={$_("history.cap_hint")}>
    <div>
      <div class="rt">
        {shown == null
          ? $_("history.cap_none")
          : $_("history.cap_last", { values: { n: shown } })}
      </div>
      {#if accountHolds}
        <div class="rd">{$_("history.cap_account", { values: { n: cap.account_max_versions } })}</div>
      {:else if cap.max_versions != null && !cap.chosen && shown === cap.max_versions}
        <div class="rd">{$_("history.cap_default")}</div>
      {/if}
    </div>
    <div class="rc">
      <span class="cx-lim">
        <button
          type="button"
          aria-label={$_("console.less")}
          disabled={shown === undefined || saving}
          onclick={() => step(-1)}><ChevronLeft size="1em" /></button
        >
        <b>{show(shown)}</b>
        <button
          type="button"
          aria-label={$_("console.more")}
          disabled={shown === undefined || saving}
          onclick={() => step(1)}><ChevronRight size="1em" /></button
        >
      </span>
    </div>
  </div>

  <Modal
    open={!!confirmPrune}
    title={$_("history.cap_confirm_title")}
    dismissible={!saving}
    onClose={() => {
      if (saving) return;
      confirmPrune = null;
      shown = cap?.max_versions;
    }}
  >
    {#if confirmPrune}
      <div class="cx-mstack">
        <p>
          {$_("history.cap_confirm_body", {
            values: { cap: confirmPrune.cap, count: confirmPrune.count },
          })}
        </p>
        <div class="cx-warnbox">
          <AlertTriangle size="1.25em" />
          <span>{$_("history.cap_confirm_note")}</span>
        </div>
      </div>
    {/if}
    {#snippet footer()}
      <Button
        variant="secondary"
        onclick={() => {
          confirmPrune = null;
          shown = cap?.max_versions;
        }}
        disabled={saving}
      >
        {$_("common.cancel")}
      </Button>
      <Button variant="danger" onclick={confirmAndApply} loading={saving}>
        {$_("history.cap_confirm_apply")}
      </Button>
    {/snippet}
  </Modal>
{/if}
