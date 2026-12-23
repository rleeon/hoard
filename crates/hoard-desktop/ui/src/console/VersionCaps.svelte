<script lang="ts">
  /**
   * The two version caps, automatic and manual, in the Collection's head as
   * pills and in Settings as rows. They step through a short list with ‹ and
   * ›; a step is applied once the presses stop, and a cap that would delete
   * stored versions asks first, exactly as the Panel always did (dry run, then
   * the same dialog).
   */
  import { _ } from "svelte-i18n";
  import { AlertTriangle, ChevronLeft, ChevronRight } from "@lucide/svelte";
  import Modal from "../lib/components/Modal.svelte";
  import Button from "../lib/components/Button.svelte";
  import * as api from "../lib/api";
  import { refreshQuota } from "../lib/stores/auth";
  import { toastError, toastSuccess } from "../lib/stores/toasts";
  import { portal } from "./portal";

  let { rows = false, onPruned = () => {} }: { rows?: boolean; onPruned?: () => void } = $props();

  const STEPS: (number | null)[] = [5, 10, 20, 50, 100, null];

  // `undefined` until the service answers; `null` is "no cap".
  let caps = $state<{ auto: number | null | undefined; manual: number | null | undefined }>({
    auto: undefined,
    manual: undefined,
  });
  $effect(() => {
    api.getMaxVersions(false).then((n) => (caps.auto = n)).catch(() => {});
    api.getMaxVersions(true).then((n) => (caps.manual = n)).catch(() => {});
  });

  /** The list to step through, with the current value in it even when it is
   *  one nobody would pick from here (37, typed in the old Panel). */
  function stepsFor(v: number | null): (number | null)[] {
    if (STEPS.includes(v)) return STEPS;
    return [
      ...STEPS.filter((s) => s !== null && v !== null && s < v),
      v,
      ...STEPS.filter((s) => s === null || (v !== null && s > v)),
    ];
  }

  let pending: ReturnType<typeof setTimeout> | null = null;
  let confirm = $state<{ cap: number; count: number; manual: boolean } | null>(null);
  let saving = $state(false);

  function step(manual: boolean, dir: 1 | -1) {
    const cur = manual ? caps.manual : caps.auto;
    if (cur === undefined) return;
    const list = stepsFor(cur);
    const next = list[Math.min(list.length - 1, Math.max(0, list.indexOf(cur) + dir))];
    if (next === cur) return;
    if (manual) caps.manual = next;
    else caps.auto = next;
    if (pending) clearTimeout(pending);
    pending = setTimeout(() => apply(manual, next), 700);
  }

  async function apply(manual: boolean, next: number | null) {
    pending = null;
    try {
      if (next != null) {
        const count = await api.previewMaxVersions(next, manual);
        if (count > 0) {
          confirm = { cap: next, count, manual };
          return;
        }
      }
      await commit(next, manual);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
      await reread(manual);
    }
  }

  async function commit(next: number | null, manual: boolean) {
    await api.setMaxVersions(next, manual);
    toastSuccess($_("dashboard.max_versions_saved"));
    refreshQuota().catch(() => {});
    onPruned();
  }

  async function reread(manual: boolean) {
    const n = await api.getMaxVersions(manual).catch(() => undefined);
    if (manual) caps.manual = n;
    else caps.auto = n;
  }

  async function confirmPrune() {
    if (!confirm) return;
    saving = true;
    try {
      await commit(confirm.cap, confirm.manual);
      confirm = null;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      saving = false;
    }
  }

  async function cancelPrune() {
    if (saving || !confirm) return;
    const manual = confirm.manual;
    confirm = null;
    await reread(manual);
  }

  const show = (v: number | null | undefined) =>
    v === undefined ? "…" : v === null ? $_("console.unlimited") : String(v);
</script>

{#snippet stepper(manual: boolean, v: number | null | undefined)}
  <button type="button" aria-label={$_("console.less")} disabled={v === undefined} onclick={() => step(manual, -1)}
    ><ChevronLeft size="1em" /></button
  >
  <b>{show(v)}</b>
  <button type="button" aria-label={$_("console.more")} disabled={v === undefined} onclick={() => step(manual, 1)}
    ><ChevronRight size="1em" /></button
  >
{/snippet}

{#each [false, true] as manual (manual)}
  {@const v = manual ? caps.manual : caps.auto}
  {#if rows}
    <div class="cx-row" data-tip={$_(manual ? "tip.max_manual" : "tip.max_versions")}>
      <div>
        <div class="rt">{$_(manual ? "console.max_manual" : "console.versions_keep")}</div>
        <div class="rd">{$_(manual ? "console.max_manual_desc" : "console.max_versions_desc")}</div>
      </div>
      <div class="rc"><span class="cx-lim">{@render stepper(manual, v)}</span></div>
    </div>
  {:else}
    <span class="cx-lim" data-tip={$_(manual ? "console.max_manual_desc" : "console.max_versions_desc")}>
      {$_(manual ? "console.max_manual" : "console.versions_keep")}
      {@render stepper(manual, v)}
    </span>
  {/if}
{/each}

<div use:portal>
  <Modal
    open={!!confirm}
    title={$_("dashboard.max_versions_confirm_title")}
    dismissible={!saving}
    onClose={cancelPrune}
  >
    {#if confirm}
      <div class="cx-mstack">
        <p>
          {$_("dashboard.max_versions_confirm_body", { values: { cap: confirm.cap, count: confirm.count } })}
        </p>
        <div class="cx-warnbox">
          <AlertTriangle size="1.25em" />
          <span>{$_("dashboard.max_versions_confirm_note")}</span>
        </div>
      </div>
    {/if}
    {#snippet footer()}
      <Button variant="secondary" onclick={cancelPrune} disabled={saving}>{$_("common.cancel")}</Button>
      <Button variant="danger" onclick={confirmPrune} loading={saving}
        >{$_("dashboard.max_versions_confirm_apply")}</Button
      >
    {/snippet}
  </Modal>
</div>
