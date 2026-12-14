<script lang="ts">
  /**
   * Space on this device: what the saves take here, and what Hoard keeps of
   * its own. The conflict copies are the one thing that grows unseen: before a
   * newer cloud version replaces a local file, the agent parks the local one,
   * and they stay for the days chosen here. Deleting asks twice: the first
   * press arms the button for a few seconds, which a controller can do and a
   * stray press cannot.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import * as api from "../../lib/api";
  import type { SpaceReport, TrackedSave } from "../../lib/api";
  import { customNames } from "../../lib/stores/gameNames";
  import { prefs, writePrefs } from "../../lib/stores/prefs";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { formatBytes, fmtRelativeTime, prettifySlug } from "../../lib/utils/format";
  import Stepper from "./Stepper.svelte";
  import { errorText } from "./prefs";

  let report = $state<SpaceReport | null>(null);
  let saves = $state<TrackedSave[]>([]);
  let names = $state<Record<string, string>>({});

  async function load() {
    const [r, t, d] = await Promise.allSettled([api.localSpace(), api.listTrackedSaves(), api.cachedDetection()]);
    if (r.status === "fulfilled") report = r.value;
    if (t.status === "fulfilled") saves = t.value;
    if (d.status === "fulfilled") {
      const n: Record<string, string> = {};
      for (const g of d.value?.games ?? []) n[g.slug] = g.display_name;
      names = n;
    }
  }
  onMount(() => void load());

  const bySave = $derived(new Map(saves.map((s) => [s.save_id, s])));
  const gameName = (slug: string) => $customNames[slug] ?? names[slug] ?? prettifySlug(slug);
  function saveName(id: string): string {
    const s = bySave.get(id);
    if (!s) return $_("console.space_gone");
    const slots = saves.filter((x) => x.game_slug === s.game_slug).length;
    return slots > 1 && s.name ? `${gameName(s.game_slug)} · ${s.name}` : gameName(s.game_slug);
  }
  /** `2026-12-03T19-26-56.4Z` back into a date. */
  function stamp(name: string | null): string | null {
    if (!name) return null;
    const iso = name.replace(/T(\d\d)-(\d\d)-(\d\d)/, "T$1:$2:$3");
    return Number.isNaN(Date.parse(iso)) ? null : iso;
  }

  /** "Ayer" reads "ayer" in the middle of a line. */
  const midSentence = (s: string) => s.charAt(0).toLocaleLowerCase() + s.slice(1);

  const here = $derived(
    saves
      .filter((s) => !s.orphan && (s.local_size_bytes ?? 0) > 0)
      .sort((a, b) => (b.local_size_bytes ?? 0) - (a.local_size_bytes ?? 0)),
  );
  const hereBytes = $derived(here.reduce((n, s) => n + (s.local_size_bytes ?? 0), 0));

  // ---- deleting, asked twice
  let armed = $state<string | null>(null);
  let armTimer: ReturnType<typeof setTimeout> | undefined;
  let busy = $state(false);
  async function clear(id: string | null) {
    const key = id ?? "*";
    if (armed !== key) {
      armed = key;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    busy = true;
    try {
      const freed = await api.clearConflicts(id);
      toastSuccess($_("console.space_freed", { values: { size: formatBytes(freed) } }));
      await load();
    } catch (e) {
      toastError(errorText(e));
    } finally {
      busy = false;
    }
  }

  const RETENTION = [3, 7, 14, 30];
  const retention = $derived($prefs?.conflict_retention_days ?? 14);
  async function setRetention(days: number) {
    try {
      await writePrefs(() => api.setConflictRetention(days));
    } catch (e) {
      toastError(errorText(e));
    }
  }
</script>

<div class="cx-row">
  <div>
    <div class="rt">{$_("console.space_conflicts")}</div>
    <div class="rd">{$_("console.space_conflicts_desc")}</div>
  </div>
  <div class="rc">
    <b class="cx-big">{report ? formatBytes(report.conflicts_bytes) : "…"}</b>
    {#if report && report.conflicts.length > 0}
      <button type="button" class="cx-btn danger" disabled={busy} data-tip={$_("tip.space_clear_all")} onclick={() => clear(null)}
        >{armed === "*" ? $_("console.space_confirm") : $_("console.space_clear_all")}</button
      >
    {/if}
  </div>
</div>
<div class="cx-row" data-tip={$_("tip.space_keep")}>
  <div>
    <div class="rt">{$_("console.space_keep")}</div>
    <div class="rd">{$_("console.space_keep_desc")}</div>
  </div>
  <div class="rc">
    <Stepper
      value={RETENTION.includes(retention) ? retention : 14}
      options={RETENTION}
      label={(d) => $_("console.stats_n_days", { values: { count: d } })}
      onchange={setRetention}
      clamp
    />
  </div>
</div>
{#each report?.conflicts ?? [] as g (g.save_id)}
  <div class="cx-row">
    <div>
      <div class="rt">{saveName(g.save_id)}</div>
      <div class="rd">
        {$_("console.space_copies", { values: { count: g.copies, size: formatBytes(g.bytes) } })}{#if stamp(g.newest)}&nbsp;·
          {$_("console.space_last", { values: { when: midSentence($fmtRelativeTime(stamp(g.newest)!)) } })}{/if}
      </div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        disabled={busy}
        data-tip={$_("tip.space_clear_game")}
        onclick={() => clear(g.save_id)}
        >{armed === g.save_id ? $_("console.space_confirm") : $_("console.space_clear")}</button
      >
    </div>
  </div>
{/each}

<div class="cx-grp">{$_("console.space_saves_here")}</div>
<div class="cx-row">
  <div>
    <div class="rt">{$_("console.space_saves_total")}</div>
    <div class="rd">{$_("console.space_saves_desc")}</div>
  </div>
  <div class="rc"><b class="cx-big">{formatBytes(hereBytes)}</b></div>
</div>
{#each here.slice(0, 6) as s (s.save_id)}
  <div class="cx-row">
    <div>
      <div class="rt">{saveName(s.save_id)}</div>
      <div class="rd mono"><PathLink path={s.local_path} /></div>
    </div>
    <div class="rc"><span class="cx-size">{formatBytes(s.local_size_bytes ?? 0)}</span></div>
  </div>
{/each}
