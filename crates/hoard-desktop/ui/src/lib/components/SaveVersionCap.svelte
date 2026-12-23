<script lang="ts">
  /**
   * One save's own cap on automatic versions (Hoard One), as the last of the
   * folder's boxes. Saves added since the cap exists start at 10, older ones
   * have none, and the user can lift it or pick another number. The account's
   * cap applies as well and the stricter one wins, so that is the one the box
   * shows, and the dialog says when it is the account's.
   *
   * Renders nothing when the server has no caps per save: self-hosted, or a
   * Hoard One older than the feature.
   *
   * A choice that would delete versions asks first.
   */
  import { AlertTriangle } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import Dialog from "../../console/Dialog.svelte";
  import Button from "./Button.svelte";
  import Modal from "./Modal.svelte";
  import * as api from "../api";
  import type { SaveVersionCap } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  let { saveId, onPruned }: { saveId: string; onPruned?: () => void } = $props();

  const STEPS = [5, 10, 20, 50, 100];

  let cap = $state<SaveVersionCap | null>(null);
  let open = $state(false);
  let saving = $state(false);
  let confirmPrune = $state<{ cap: number; count: number } | null>(null);

  $effect(() => {
    const id = saveId;
    cap = null;
    open = false;
    if (!id) return;
    api
      .getSaveVersionCap(id)
      .then((c) => {
        if (id === saveId) cap = c;
      })
      .catch(() => {});
  });

  /** The choices, with the current one among them even when it is a number
   *  nobody would pick from here (37, set from the CLI). */
  const choices = $derived.by<(number | null)[]>(() => {
    const own = cap?.max_versions;
    const all = own == null || STEPS.includes(own) ? STEPS : [...STEPS, own].sort((a, b) => a - b);
    return [...all, null];
  });

  const accountHolds = $derived(
    cap?.account_max_versions != null &&
      (cap.max_versions == null || cap.account_max_versions < cap.max_versions),
  );
  const kept = $derived(accountHolds ? cap!.account_max_versions : (cap?.max_versions ?? null));
  const show = (n: number | null) =>
    n === null ? $_("console.versions_all") : $_("console.keep_last", { values: { n } });

  function fail(e: unknown) {
    toastError(typeof e === "string" ? e : (e as Error).message);
  }

  async function pick(next: number | null) {
    if (saving) return;
    if (next === cap?.max_versions) {
      open = false;
      return;
    }
    saving = true;
    try {
      if (next !== null) {
        // Dry run first: a lower cap deletes versions, and that is asked
        // before it happens. Lifting it never deletes anything.
        const preview = await api.setSaveVersionCap(saveId, next, true);
        if (preview.pruned > 0) {
          open = false;
          confirmPrune = { cap: next, count: preview.pruned };
          return;
        }
      }
      await commit(next);
    } catch (e) {
      fail(e);
    } finally {
      saving = false;
    }
  }

  async function commit(next: number | null) {
    cap = await api.setSaveVersionCap(saveId, next, false);
    open = false;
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
  <button type="button" class="cx-box" data-tip={$_("tip.versions_keep")} onclick={() => (open = true)}>
    <small>{$_("console.versions_keep")}</small><b>{show(kept)}</b>
  </button>

  <Dialog {open} title={$_("console.versions_keep")} dismissible={!saving} onClose={() => (open = false)}>
    <p>{$_("history.cap_hint")}</p>
    <div class="cx-caps">
      {#each choices as n (n)}
        <button
          type="button"
          class="cx-choice"
          aria-pressed={n === cap.max_versions}
          data-nav-start={n === cap.max_versions ? "" : undefined}
          disabled={saving}
          onclick={() => void pick(n)}><b>{show(n)}</b></button
        >
      {/each}
    </div>
    {#if accountHolds}
      <p class="note">{$_("history.cap_account", { values: { n: cap.account_max_versions } })}</p>
    {/if}
    {#snippet actions()}
      <button type="button" class="cx-btn muted" disabled={saving} onclick={() => (open = false)}
        >{$_("common.close")}</button
      >
    {/snippet}
  </Dialog>

  <Modal
    open={!!confirmPrune}
    title={$_("history.cap_confirm_title")}
    dismissible={!saving}
    onClose={() => {
      if (!saving) confirmPrune = null;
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
      <Button variant="secondary" onclick={() => (confirmPrune = null)} disabled={saving}>
        {$_("common.cancel")}
      </Button>
      <Button variant="danger" onclick={confirmAndApply} loading={saving}>
        {$_("history.cap_confirm_apply")}
      </Button>
    {/snippet}
  </Modal>
{/if}
