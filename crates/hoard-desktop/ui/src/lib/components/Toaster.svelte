<script lang="ts">
  /**
   * Bottom-right stack of toast notifications.
   *
   * Listens to the global `toasts` store; each entry renders with an icon
   * matching its kind. Click to dismiss early; otherwise they auto-fade
   * after their `duration`.
   */
  import { fly } from "svelte/transition";
  import { Check, CircleAlert, Info, X } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { toasts, dismissToast } from "../stores/toasts";
  import Coded from "./Coded.svelte";

  const ICONS = {
    info: Info,
    success: Check,
    error: CircleAlert,
  } as const;
</script>

<div
  data-nav-hint-avoid
  class="cx-toasts pointer-events-none fixed bottom-4 right-4 z-50 flex flex-col gap-2"
  role="region"
  aria-label={$_("common.notifications")}
  aria-live="polite"
>
  {#each $toasts as toast (toast.id)}
    {@const Icon = ICONS[toast.kind]}
    <div class="toast pointer-events-auto {toast.kind}" transition:fly={{ y: 12, duration: 180 }}>
      <span class="ic" aria-hidden="true"><Icon size="1.15em" /></span>
      <p class="min-w-0 flex-1">
        <Coded text={toast.message} />
        {#if toast.count > 1}
          <span class="n">×{toast.count}</span>
        {/if}
      </p>
      <button
        type="button"
        class="x"
        aria-label={$_("common.dismiss")}
        onclick={() => dismissToast(toast.id)}
      >
        <X size="1em" />
      </button>
    </div>
  {/each}
</div>

<style>
  /* The console's pill, opaque and plain: no tinted card per kind, only the
     icon says which (ink for done, grey for news, red for a failure). It hangs
     outside `.cx`, so it is sized with `--vu` and carries its own inks. */
  .cx-toasts {
    --u: var(--vu, 1px);
    width: min(calc(var(--u) * 400), calc(100vw - 2rem));
  }
  .toast {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 12);
    padding: calc(var(--u) * 11) calc(var(--u) * 10) calc(var(--u) * 11) calc(var(--u) * 18);
    border-radius: calc(var(--u) * 26);
    border: 1px solid oklch(0.27 0.012 160);
    background: oklch(0.2 0.01 160);
    color: oklch(0.96 0.004 160);
    font-size: calc(var(--u) * 14);
    font-weight: 900;
    line-height: 1.35;
  }
  .ic {
    display: flex;
    flex-shrink: 0;
  }
  .info .ic {
    color: oklch(0.57 0.01 160);
  }
  .error .ic {
    color: oklch(0.68 0.19 25);
  }
  .n {
    margin-left: calc(var(--u) * 6);
    padding: calc(var(--u) * 1) calc(var(--u) * 8);
    border-radius: 999px;
    background: oklch(0.25 0.012 160);
    color: oklch(0.76 0.008 160);
    font-size: calc(var(--u) * 12);
    font-variant-numeric: tabular-nums;
  }
  .x {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: calc(var(--u) * 30);
    height: calc(var(--u) * 30);
    border-radius: 999px;
    color: oklch(0.57 0.01 160);
    transition:
      background-color 0.12s,
      color 0.12s;
  }
  .x:hover {
    background: oklch(1 0 0 / 0.08);
    color: oklch(0.96 0.004 160);
  }
</style>
