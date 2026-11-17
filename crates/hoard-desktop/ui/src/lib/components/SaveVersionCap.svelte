<script lang="ts">
  /**
   * One save's own cap on automatic versions (Hoard One). Saves added since
   * the cap exists start at 10, older ones have none, and the user can lift
   * it or pick another number. The account's cap applies as well and the
   * stricter one wins, so it is mentioned when it is the one holding.
   *
   * Renders nothing when the server has no caps per save: self-hosted, or a
   * Hoard One older than the feature.
   */
  import { AlertTriangle, Layers } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import Button from "./Button.svelte";
  import Modal from "./Modal.svelte";
  import * as api from "../api";
  import type { SaveVersionCap } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  let {
    saveId,
    onPruned,
    class: klass = "",
  }: { saveId: string; onPruned?: () => void; class?: string } = $props();

  let cap = $state<SaveVersionCap | null>(null);
  let editing = $state(false);
  let input = $state<number | null>(null);
  let saving = $state(false);
  let confirmPrune = $state<{ cap: number; count: number } | null>(null);

  $effect(() => {
    const id = saveId;
    cap = null;
    editing = false;
    if (!id) return;
    api
      .getSaveVersionCap(id)
      .then((c) => {
        if (id === saveId) cap = c;
      })
      .catch(() => {});
  });

  const accountHolds = $derived(
    cap?.account_max_versions != null &&
      (cap.max_versions == null || cap.account_max_versions < cap.max_versions),
  );

  function fail(e: unknown) {
    toastError(typeof e === "string" ? e : (e as Error).message);
  }

  function startEdit() {
    input = cap?.max_versions ?? 10;
    editing = true;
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
      fail(e);
    } finally {
      saving = false;
    }
  }

  async function commit(next: number | null) {
    cap = await api.setSaveVersionCap(saveId, next, false);
    editing = false;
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
  <div
    class="flex flex-wrap items-center gap-2 text-xs text-zinc-400 {klass}"
    title={$_("history.cap_hint")}
  >
    <Layers size={13} class="text-zinc-500" />
    {#if editing}
      <span class="text-zinc-500">{$_("history.cap_keep")}</span>
      <input
        type="number"
        min="1"
        max="10000"
        bind:value={input}
        disabled={saving}
        class="w-16 rounded-md border border-white/[0.08] bg-zinc-900 px-2 py-1 text-xs text-zinc-200 [appearance:textfield] focus:border-emerald-500/40 focus:outline-none disabled:opacity-50 [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
        onkeydown={(e) => {
          if (e.key === "Enter") apply(input);
          if (e.key === "Escape") editing = false;
        }}
      />
      <span class="text-zinc-500">{$_("history.cap_automatic")}</span>
      <Button
        variant="secondary"
        class="!px-2.5 !py-1 !text-xs"
        onclick={() => apply(input)}
        loading={saving}
      >
        {$_("history.cap_apply")}
      </Button>
      <Button
        variant="ghost"
        class="!px-2 !py-1 !text-xs"
        onclick={() => (editing = false)}
        disabled={saving}
      >
        {$_("common.cancel")}
      </Button>
    {:else}
      {#if cap.max_versions != null}
        <span class="text-zinc-300">
          {$_("history.cap_last", { values: { n: cap.max_versions } })}
        </span>
        {#if !cap.chosen}
          <span class="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10px] text-zinc-500">
            {$_("history.cap_default")}
          </span>
        {/if}
      {:else}
        <span class="text-zinc-300">{$_("history.cap_none")}</span>
      {/if}
      <button
        type="button"
        class="text-zinc-500 underline-offset-2 hover:text-zinc-200 hover:underline"
        onclick={startEdit}
      >
        {cap.max_versions != null ? $_("history.cap_change") : $_("history.cap_set")}
      </button>
      {#if cap.max_versions != null}
        <span class="text-zinc-700">·</span>
        <button
          type="button"
          class="text-zinc-500 underline-offset-2 hover:text-zinc-200 hover:underline disabled:opacity-50"
          disabled={saving}
          onclick={() => apply(null)}
        >
          {$_("history.cap_lift")}
        </button>
      {/if}
      {#if accountHolds}
        <span class="text-amber-300/80">
          {$_("history.cap_account", { values: { n: cap.account_max_versions } })}
        </span>
      {/if}
    {/if}
  </div>

  <Modal
    open={!!confirmPrune}
    title={$_("history.cap_confirm_title")}
    dismissible={!saving}
    onClose={() => {
      if (!saving) confirmPrune = null;
    }}
  >
    {#if confirmPrune}
      <div class="space-y-3 text-sm text-zinc-300">
        <p>
          {$_("history.cap_confirm_body", {
            values: { cap: confirmPrune.cap, count: confirmPrune.count },
          })}
        </p>
        <div
          class="flex items-start gap-2 rounded-md border border-amber-500/20 bg-amber-500/5 p-3 text-xs text-amber-200"
        >
          <AlertTriangle size={14} class="mt-0.5 shrink-0" />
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
