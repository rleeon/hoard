<script lang="ts">
  /**
   * Settings › System › Logs: the end of the window's and the service's logs,
   * merged. People come here to copy lines into a bug report, so what matters
   * is the filter and the copy; the newest line goes first, and the copy keeps
   * the file's order, which is what reads right in a report.
   *
   * The lines are part of the page and not a box of their own: with nothing
   * further down to focus, the arrows scroll the page (`spatialNav`), so the
   * d-pad reads them. Only the newest few hundred are drawn at a time, since
   * every line is painted on the CPU under WebKitGTK.
   */
  import { onMount } from "svelte";
  import { _, locale } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { Copy, FolderOpen, RefreshCw } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import type { LogLine } from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { intlLocale } from "../../lib/utils/format";
  import { glide } from "../glide";

  type Level = "all" | "ERROR" | "WARN" | "INFO" | "DEBUG";
  const LEVELS: { id: Level; key: string }[] = [
    { id: "all", key: "logs.level_all" },
    { id: "ERROR", key: "logs.level_error" },
    { id: "WARN", key: "logs.level_warn" },
    { id: "INFO", key: "logs.level_info" },
    { id: "DEBUG", key: "logs.level_debug" },
  ];
  const PAGE = 200;

  let lines = $state<LogLine[]>([]);
  let path = $state("");
  let loading = $state(true);
  let query = $state("");
  let level = $state<Level>("all");
  let shown = $state(PAGE);

  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  async function reload() {
    loading = true;
    try {
      lines = await api.tailLogs(1000);
    } catch (e) {
      toastError(errText(e));
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void reload();
    api.logsPath().then((p) => (path = p), () => {});
  });

  // In the files' order; the newest are drawn first further down.
  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return lines.filter(
      (l) =>
        (level === "all" || l.level === level) &&
        (!q || l.message.toLowerCase().includes(q) || l.timestamp.toLowerCase().includes(q)),
    );
  });
  const drawn = $derived(filtered.slice(-shown).reverse());

  $effect(() => {
    // A new filter starts from the top of the list again.
    void query;
    void level;
    shown = PAGE;
  });

  async function copyAll() {
    try {
      await navigator.clipboard.writeText(
        filtered.map((l) => `${l.timestamp} [${l.source}] ${l.level} ${l.message}`).join("\n"),
      );
      toastSuccess($_("logs.copied_toast", { values: { count: filtered.length } }));
    } catch (e) {
      toastError(errText(e));
    }
  }

  // The hour for today's lines, the day and the hour for older ones. Made once
  // per language: a formatter per line is what a thousand lines can't afford.
  const hms = { hour: "2-digit", minute: "2-digit", second: "2-digit" } as const;
  const timeFmt = $derived(new Intl.DateTimeFormat(intlLocale($locale), hms));
  const dayFmt = $derived(new Intl.DateTimeFormat(intlLocale($locale), { day: "2-digit", month: "2-digit", ...hms }));
  const today = new Date().toDateString();
  function when(iso: string): string {
    const d = new Date(iso);
    if (!iso || Number.isNaN(d.getTime())) return iso;
    return (d.toDateString() === today ? timeFmt : dayFmt).format(d);
  }
</script>

<div class="cx-row">
  <div>
    <div class="rt">{$_("console.logs_folder")}</div>
    <div class="rd">{$_("console.logs_desc")}</div>
    {#if path}<div class="rd mono"><PathLink {path} /></div>{/if}
  </div>
  <div class="rc">
    {#if path}
      <button
        type="button"
        class="cx-btn muted"
        data-tip={$_("tip.logs_open")}
        onclick={() => api.openFolder(path).catch((e) => toastError(errText(e)))}
        ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
      >
    {/if}
    <button type="button" class="cx-btn muted" disabled={loading} data-tip={$_("tip.logs_reload")} onclick={reload}
      ><RefreshCw size="1.05em" />{$_("logs.reload")}</button
    >
    <button type="button" class="cx-btn" disabled={filtered.length === 0} data-tip={$_("tip.logs_copy")} onclick={copyAll}
      ><Copy size="1.05em" />{$_("logs.copy")}</button
    >
  </div>
</div>

<div class="cx-logbar">
  <div class="cx-seg" role="group" use:glide>
    {#each LEVELS as l (l.id)}
      <button type="button" aria-pressed={level === l.id} onclick={() => (level = l.id)}>{$_(l.key)}</button>
    {/each}
  </div>
  <input
    class="cx-input"
    type="search"
    bind:value={query}
    placeholder={$_("logs.filter_placeholder")}
    aria-label={$_("logs.filter_placeholder")}
  />
  <span class="cx-logcount"
    >{$_("logs.summary", { values: { shown: filtered.length, total: lines.length } })}</span
  >
</div>

{#if loading && lines.length === 0}
  <p class="cx-logempty">{$_("common.loading")}</p>
{:else if filtered.length === 0}
  <p class="cx-logempty">
    {$_("logs.empty_title")}<br />
    <span>{lines.length === 0 ? $_("logs.empty_no_logs") : $_("logs.empty_no_match")}</span>
  </p>
{:else}
  <div class="cx-log" role="log">
    {#each drawn as line, i (filtered.length - i)}
      <div class="ln">
        <span class="t" data-tip={line.timestamp}>{when(line.timestamp)}</span>
        <span class="s" data-tip={$_(line.source === "service" ? "logs.source_service" : "logs.source_app")}
          >{$_(line.source === "service" ? "logs.source_service_short" : "logs.source_app_short")}</span
        >
        <span class="lv {line.level.toLowerCase()}">{line.level || "·"}</span>
        <span class="m">{line.message}</span>
      </div>
    {/each}
  </div>
  {#if filtered.length > shown}
    <div class="cx-logmore">
      <button type="button" class="cx-btn muted" onclick={() => (shown += PAGE)}
        >{$_("console.logs_more", { values: { count: Math.min(PAGE, filtered.length - shown) } })}</button
      >
    </div>
  {/if}
{/if}
