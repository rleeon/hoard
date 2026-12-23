<script lang="ts">
  /** The three on-device models under About: which build runs here, and one
   *  button to look for new ones now. They update by themselves, so there is no
   *  "update" here: the button only saves waiting for the daily check, and what it
   *  finds is already in use when it answers. */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { AI_NAMES, aiCheck, aiStatus, type AiModel, type AiStatus } from "../../lib/stores/aiModels";
  import { toastError, toastInfo, toastSuccess } from "../../lib/stores/toasts";
  import { fmtRelativeTime } from "../../lib/utils/format";

  let status = $state<AiStatus | null>(null);
  let checking = $state(false);

  onMount(() => {
    void aiStatus().then((s) => (status = s));
  });

  const rows = $derived(
    status
      ? ([
          { model: "saves", build: status.saves_build, on: status.saves_mode !== "off" },
          { model: "process", build: status.process_build, on: status.process_enabled },
          { model: "compress", build: status.compress_build, on: status.compress_enabled },
        ] as { model: AiModel; build: number; on: boolean }[])
      : [],
  );

  const every = $derived.by(() => {
    const m = status?.every_minutes ?? 1440;
    if (m === 1440) return $_("console.ai_every_day");
    if (m % 60 === 0) return $_("console.ai_every_hours", { values: { count: m / 60 } });
    return $_("console.ai_every_minutes", { values: { count: m } });
  });

  const last = $derived(
    status && status.checked_at > 0
      ? $_("console.ai_last_check", {
          values: { when: $fmtRelativeTime(new Date(status.checked_at * 1000).toISOString()) },
        })
      : $_("console.ai_never_checked"),
  );

  async function check() {
    if (checking) return;
    checking = true;
    try {
      const r = await aiCheck();
      status = r.status;
      if (r.installed.length === 0) toastInfo($_("console.ai_none"));
      for (const m of r.installed) {
        toastSuccess($_("console.ai_found", { values: { model: AI_NAMES[m.model], build: m.build } }));
      }
    } catch (e) {
      console.warn("ai check failed:", e);
      toastError($_("console.ai_check_failed"));
      void aiStatus().then((s) => s && (status = s));
    } finally {
      checking = false;
    }
  }
</script>

{#if status}
  <div class="cx-row ai">
    <div class="hd">
      <div>
        <div class="rt">{$_("console.ai_models")}</div>
        <div class="rd">{$_("console.ai_models_desc", { values: { every } })} {last}</div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn" disabled={checking} data-tip={$_("tip.ai_check")} onclick={check}
          >{checking ? $_("console.ai_checking") : $_("console.ai_check")}</button
        >
      </div>
    </div>
    <table>
      <thead>
        <tr>
          <th>{$_("console.ai_col_model")}</th>
          <th>{$_("console.ai_col_for")}</th>
          <th>{$_("console.ai_col_version")}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as r (r.model)}
          <tr>
            <td class="nm">{AI_NAMES[r.model]}</td>
            <td>{$_(`console.ai_role_${r.model}`)}</td>
            <td class="num">{r.build}{#if !r.on}<span class="off"> · {$_("console.ai_off")}</span>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<style>
  .ai {
    display: block;
    padding: calc(var(--u) * 18) calc(var(--u) * 20) calc(var(--u) * 10) calc(var(--u) * 24);
  }
  .hd {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 18);
    margin-bottom: calc(var(--u) * 8);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    text-align: left;
    color: var(--ink3);
    font-size: calc(var(--u) * 12);
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: calc(var(--u) * 8) calc(var(--u) * 12) calc(var(--u) * 8) 0;
  }
  td {
    padding: calc(var(--u) * 11) calc(var(--u) * 12) calc(var(--u) * 11) 0;
    border-top: 1px solid var(--line);
    font-weight: 650;
    font-size: calc(var(--u) * 14);
    color: var(--ink2);
  }
  td.nm {
    color: var(--ink);
    font-weight: 850;
    font-size: calc(var(--u) * 15);
  }
  .num {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .off {
    color: var(--ink3);
  }
</style>
