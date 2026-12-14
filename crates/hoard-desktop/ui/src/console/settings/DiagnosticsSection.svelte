<script lang="ts">
  /**
   * Settings › System › Diagnostics, shown once unlocked (five taps on the
   * version). Two read-only tools for whoever is chasing a problem: how each
   * folder's watcher stands right now, refreshed every two seconds while the
   * section is open, and the detection replayed for one slug, every step with
   * what it kept and what it dropped. Nothing here writes to the detection cache
   * or to `state.json`.
   */
  import { onDestroy, onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { Check, Copy, Search, X } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";

  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  // ---- watchers
  let slots = $state<api.AgentSlotStatus[]>([]);
  let now = $state(Date.now());
  let timer: ReturnType<typeof setInterval> | null = null;

  async function refresh() {
    try {
      slots = await api.agentStatus();
    } catch (e) {
      console.warn("agentStatus failed:", e);
    }
    now = Date.now();
  }
  onMount(() => {
    void refresh();
    timer = setInterval(refresh, 2000);
  });
  onDestroy(() => {
    if (timer) clearInterval(timer);
  });

  /** How far `iso` is from now, both ways: the last event was, the next copy
   *  will be. */
  function ago(iso: string | null): string {
    if (!iso) return "—";
    const t = new Date(iso).getTime();
    if (Number.isNaN(t)) return iso;
    const secs = Math.round((now - t) / 1000);
    const abs = Math.abs(secs);
    if (abs < 5) return $_("history.relative_just_now");
    const span =
      abs < 60
        ? `${abs} s`
        : abs < 3600
          ? `${Math.floor(abs / 60)} min`
          : `${Math.floor(abs / 3600)} h`;
    return $_(secs >= 0 ? "console.diag_ago" : "console.diag_in", { values: { span } });
  }

  // ---- detection, one slug
  let slug = $state("");
  let running = $state(false);
  let trace = $state<api.DetectionTrace | null>(null);

  async function run() {
    const s = slug.trim();
    if (!s) return;
    running = true;
    try {
      trace = await api.detectionDiagnostics(s);
    } catch (e) {
      toastError(errText(e));
      trace = null;
    } finally {
      running = false;
    }
  }

  async function copyTrace() {
    if (!trace) return;
    try {
      await navigator.clipboard.writeText(JSON.stringify(trace, null, 2));
      toastSuccess($_("console.diag_copied"));
    } catch (e) {
      toastError(errText(e));
    }
  }
</script>

<div class="cx-grp">{$_("diagnostics.heading")}</div>
{#each slots as s (s.save_id)}
  <div class="cx-row">
    <div>
      <div class="rt">
        {s.display_name}
        <span class="cx-tag" class:warn={!s.watcher_armed}
          >{$_(s.watcher_armed ? "diagnostics.watcher_armed" : "diagnostics.watcher_off")}</span
        >
        {#if s.process_running}<span class="cx-tag on">{$_("diagnostics.process_running")}</span>{/if}
      </div>
      <div class="rd mono"><PathLink path={s.path} /></div>
      <div class="rd">
        {$_("diagnostics.last_fs_event")}: {ago(s.last_fs_event_at)}&nbsp;·
        {$_("diagnostics.next_backup")}: {ago(s.next_scheduled_backup_at)}
      </div>
    </div>
  </div>
{:else}
  <div class="cx-row">
    <div><div class="rd">{$_("diagnostics.agent_stopped")}</div></div>
  </div>
{/each}

<div class="cx-grp">{$_("diagnostics.title")}</div>
<div class="cx-row">
  <div>
    <div class="rt">{$_("diagnostics.slug_label")}</div>
    <div class="rd">{$_("console.diag_slug_desc")}</div>
  </div>
  <div class="rc">
    <input
      class="cx-input"
      type="text"
      bind:value={slug}
      placeholder="stardew-valley"
      aria-label={$_("diagnostics.slug_label")}
      spellcheck="false"
      autocapitalize="off"
      onkeydown={(e) => {
        if (e.key === "Enter") void run();
      }}
    />
    <button type="button" class="cx-btn" disabled={running || !slug.trim()} onclick={run}
      ><Search size="1.05em" />{$_("diagnostics.run_button")}</button
    >
  </div>
</div>

{#if trace}
  <div class="cx-row">
    <div>
      <div class="rt">{trace.slug}</div>
      <div class="rd">{$_("console.diag_steps", { values: { count: trace.attempts.length } })}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={copyTrace}
        ><Copy size="1.05em" />{$_("logs.copy")}</button
      >
    </div>
  </div>
  {#each trace.attempts as step, i (i)}
    <div class="cx-trace">
      <div class="k"><span class="n">{i + 1}</span>{step.kind}</div>
      {#if step.template}<div class="tpl mono">{step.template}</div>{/if}
      {#each step.kept ?? [] as p (p)}
        <div class="p kept mono"><Check size="1em" /><PathLink path={p} /></div>
      {/each}
      {#each step.dropped ?? [] as d (d.path)}
        <div class="p dropped mono"><X size="1em" /><PathLink path={d.path} /> <span class="why">{d.reason}</span></div>
      {/each}
      {#if (step.expanded?.length ?? 0) > 0 && !step.kept?.length && !step.dropped?.length}
        {#each step.expanded ?? [] as p (p)}
          <div class="p mono"><PathLink path={p} /></div>
        {/each}
      {/if}
    </div>
  {/each}
{:else}
  <p class="cx-logempty">{$_("diagnostics.no_trace")}</p>
{/if}
