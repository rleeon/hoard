<script lang="ts">
  /**
   * Stats: the year in play on one screen. The totals, the calendar of the
   * days played and the games that took the most of them, from every device
   * the account has, or from this one when there is no account to ask, the
   * server is out of reach, or the hours are kept on this device (Settings ›
   * Stats). The shareable card opens over it, without leaving the console.
   */
  import { onMount } from "svelte";
  import { get } from "svelte/store";
  import { _ } from "svelte-i18n";
  import { Camera } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import type { PlaytimeSummary, TrackedSave } from "../../lib/api";
  import Cover from "../../lib/components/Cover.svelte";
  import WrappedCard from "../../lib/pro/WrappedCard.svelte";
  import { byKeys } from "../../lib/actions/spatialNav";
  import { cloud } from "../../lib/stores/cloud";
  import { customNames, gameTitle, learnNames } from "../../lib/stores/gameNames";
  import { prefs } from "../../lib/stores/prefs";
  import { fmtDate, fmtNumber } from "../../lib/utils/format";
  import { buildGames, shortHours } from "../collection/model";
  import { openGame } from "../collection/open";
  import Stepper from "../settings/Stepper.svelte";
  import RunAndRecord from "./RunAndRecord.svelte";
  import { dayKey, months, openingYear, topGames, yearStats, yearsOf } from "./stats";
  import { askAllHours } from "../allHours";
  import { keep, lastSeen } from "../lastSeen";

  /** Covers in the podium, and rows under it before asking for more. */
  const PODIUM = 3;
  const ROWS = 8;

  type Seen = {
    summary: PlaytimeSummary | null;
    everywhere: boolean;
    tracked: TrackedSave[];
    appIds: Record<string, number>;
    names: Record<string, string>;
    inCollection: Set<string>;
    lifetime: number;
  };
  // Drawn at once from the last visit; `load` refreshes it behind.
  const seen = lastSeen<Seen>("stats");
  let summary = $state<PlaytimeSummary | null>(seen?.summary ?? null);
  let everywhere = $state(seen?.everywhere ?? true);
  let tracked = $state<TrackedSave[]>(seen?.tracked ?? []);
  let appIds = $state<Record<string, number>>(seen?.appIds ?? {});
  let names = $state<Record<string, string>>(seen?.names ?? {});
  let inCollection = $state<Set<string>>(seen?.inCollection ?? new Set());
  let loaded = $state(seen != null);
  let lifetime = $state(seen?.lifetime ?? 0);
  const keepNow = () =>
    keep<Seen>("stats", {
      ...$state.snapshot({ summary, everywhere, tracked, appIds, names, lifetime }),
      inCollection,
    });

  const today = new Date();
  /** The year picked with the arrows; until then, `openingYear`. */
  let pickedYear = $state<number | null>(null);

  /** This device's hours first, as soon as they are here; every device's
   *  when the server answers. Waiting for it drew an empty page for as long
   *  as a bad network took to give up. */
  async function load() {
    void api.cloudCurrentAccount().then(
      (a) => {
        lifetime = a?.lifetime_storage_bytes ?? 0;
        keepNow();
      },
      () => {},
    );
    const [local, t, d, p] = await Promise.allSettled([
      api.listPlaytime(),
      api.listTrackedSaves(),
      api.cachedDetection(),
      api.listPlaytimeGames(),
    ]);
    const mine = local.status === "fulfilled" ? local.value : null;
    tracked = t.status === "fulfilled" ? t.value.filter((s) => !s.orphan) : [];
    const detected = d.status === "fulfilled" ? (d.value?.games ?? []) : [];
    const played = p.status === "fulfilled" ? p.value : [];
    const place = (playtime: PlaytimeSummary | null) => {
      const games = buildGames({ tracked, detected, played, playtime: mine, allHours: playtime });
      const ids: Record<string, number> = {};
      const named: Record<string, string> = {};
      for (const g of games) {
        if (g.steamAppId != null) ids[g.slug] = g.steamAppId;
        if (g.catalogName) named[g.slug] = g.catalogName;
      }
      appIds = ids;
      names = named;
      learnNames(named);
      inCollection = new Set(games.map((g) => g.slug));
    };
    const has = (s: PlaytimeSummary | null) => !!s && Object.values(s.days ?? {}).some((v) => v > 0);
    // A page drawn from the last visit already shows the best it had: this
    // device's hours alone wait for the server's answer instead of replacing it.
    if (!seen) {
      everywhere = false;
      summary = mine;
      place(mine);
      loaded = true;
      keepNow();
    }

    // Every device's hours come from the server; this device's stay the answer
    // when that one is empty (signed out, offline) or the hours stay here.
    if (get(prefs)?.wrapple_telemetry === false) {
      everywhere = !has(mine);
      summary = mine;
      place(mine);
      loaded = true;
      keepNow();
      return;
    }
    const all = await askAllHours();
    if (has(all) || !has(mine)) {
      everywhere = true;
      summary = all ?? mine;
    } else {
      everywhere = false;
      summary = mine;
    }
    place(summary);
    loaded = true;
    keepNow();
  }
  onMount(() => void load());

  const days = $derived(summary?.days ?? {});
  const years = $derived(yearsOf(days, today).slice().reverse());
  const year = $derived(pickedYear ?? openingYear(days, today));
  const s = $derived(yearStats(days, year, today));
  const top = $derived(summary ? topGames(summary, year) : []);
  const peak = $derived(top[0]?.secs ?? 1);
  const rest = $derived(top.slice(PODIUM));
  let allRows = $state(false);
  const cal = $derived(months(days, year, today));
  const todayKey = dayKey(today);
  /** "502 h" as the number and its unit, the unit drawn smaller beside it. */
  const bigHours = $derived.by(() => {
    const text = shortHours(s.total);
    const at = text.lastIndexOf(" ");
    return at > 0 ? { n: text.slice(0, at), unit: text.slice(at + 1) } : { n: text, unit: "" };
  });

  /** A day's `YYYY-MM-DD` or a month's `YYYY-MM` as a date (a month's 1st). */
  function keyDate(key: string): Date {
    const [y, m, d] = key.split("-").map(Number);
    return new Date(y, m - 1, d || 1);
  }
  const dayText = (key: string) => $fmtDate(keyDate(key), { day: "numeric", month: "long" });

  // ---- a day or a month picked on the calendar: what was played in it
  // Clicked, or reached with the arrows (landing on a day is picking it, as on
  // the grid of games). The line under the calendar tells about it, and with
  // none picked about the year's fullest day. A month is picked by its name,
  // over its squares.
  let picked = $state<string | null>(null);
  $effect(() => {
    void year;
    picked = null;
    allRows = false;
  });
  const shown = $derived(picked ?? s.busiest);
  const pickedDay = $derived.by(() => {
    if (!shown) return null;
    const month = shown.length === 7;
    const daily = summary?.daily_by_game ?? {};
    const keys = month ? Object.keys(daily).filter((k) => k.startsWith(`${shown}-`)) : [shown];
    const bySlug: Record<string, number> = {};
    for (const k of keys) for (const [slug, secs] of Object.entries(daily[k] ?? {})) bySlug[slug] = (bySlug[slug] ?? 0) + secs;
    const total = month ? (cal.find((m) => m.key === shown)?.secs ?? 0) : (days[shown] ?? 0);
    const games = Object.entries(bySlug)
      .filter(([slug, secs]) => slug !== "__other__" && secs > 0)
      .sort((a, b) => b[1] - a[1]);
    return { key: shown, month, total, games };
  });
  const pickText = (key: string) =>
    key.length === 7
      ? $fmtDate(keyDate(key), { month: "long", year: "numeric" })
      : $fmtDate(keyDate(key), { weekday: "long", day: "numeric", month: "long" });

  let showCard = $state(false);
  // Everything ever stored when the server counts it, what is stored now when not.
  const hoarded = $derived(lifetime > 0 ? lifetime : tracked.reduce((n, t) => n + (t.total_size_bytes || 0), 0));
</script>

{#snippet game(g: { slug: string; secs: number }, rank: number)}
  <button
    type="button"
    class="cx-stgame"
    disabled={!inCollection.has(g.slug)}
    data-tip={inCollection.has(g.slug) ? $_("tip.open_game") : undefined}
    onclick={() => openGame(g.slug, "stats")}
  >
    <span class="cvbox">
      <Cover appId={appIds[g.slug] ?? null} slug={g.slug} name={$gameTitle(g.slug)} class="cv" />
      {#if rank <= PODIUM}<span class="rank">{rank}</span>{/if}
    </span>
    {#if rank <= PODIUM}
      <span class="t">{$gameTitle(g.slug)}</span>
      <span class="h">{shortHours(g.secs)}</span>
    {:else}
      <span class="n">{rank}</span>
      <span class="x"
        ><span class="t">{$gameTitle(g.slug)}</span><span class="bar"><i style:width="{(g.secs / peak) * 100}%"></i></span
        ></span
      >
      <span class="h">{shortHours(g.secs)}</span>
    {/if}
  </button>
{/snippet}

<!-- No title: the lit tab of the bar says where this is, as on every other
     page. The year sits over the number it decides. -->
<div
  class="cx-page scroll cx-stats"
  data-nav-region
  role="region"
  aria-label={$_("console.stats")}
  data-back="console.hint_menu"
>
  <div class="cx-poster">
    <div class="year">
      <div class="tools">
        {#if years.length > 1}
          <Stepper value={year} options={years} label={String} onchange={(y) => (pickedYear = y)} clamp />
        {:else}
          <span class="cx-lim"><b>{year}</b></span>
        {/if}
        <button
          type="button"
          class="cx-btn"
          disabled={!loaded || s.total === 0}
          data-tip={$_("tip.share_card")}
          onclick={() => (showCard = true)}><Camera size="1.05em" />{$_("console.stats_share_card")}</button
        >
      </div>
      {#if loaded && s.total === 0 && top.length === 0}
        <p class="cx-stempty">{$_("wrapped.no_hours_yet")}</p>
      {:else if loaded}
        <div class="big" aria-label="{shortHours(s.total)} · {$_('wrapped.hours_played')}">
          <b>{bigHours.n}</b>{#if bigHours.unit}<span>{bigHours.unit}</span>{/if}
        </div>
        <div class="lead">
          {$_("console.stats_lead", { values: { year, count: top.length } })}<span
            >{$_(everywhere ? "console.stats_all_devices" : "console.stats_this_device")}</span
          >
        </div>
        {#if s.active > 0}
          <div class="cx-gsfacts">
            <div>
              <div class="k">{$_("wrapped.card_active_days")}</div>
              <div class="v">{$fmtNumber(s.active)}</div>
              <div class="s">
                {$_(year === today.getFullYear() ? "console.stats_days_of" : "console.stats_days_of_past", {
                  values: { count: s.outOf },
                })}
              </div>
            </div>
            <RunAndRecord days={s.days} {today} />
          </div>
        {/if}
      {/if}
    </div>
    {#if loaded && top.length > 0}
      <div class="podium">
        {#each top.slice(0, PODIUM) as g, i (g.slug)}{@render game(g, i + 1)}{/each}
      </div>
    {/if}
  </div>

  {#if loaded && s.active > 0}
    <section class="cx-row cx-stcard">
      <h2 class="rt">{$_("console.stats_your_year")}</h2>
      <!-- Twelve wall-calendar months. The month's name picks the month,
           a square its day. One stop for Tab, the picked one: it was 361. -->
      <div class="cx-cal">
        {#each cal as m (m.key)}
          <div class="m" class:now={m.key === todayKey.slice(0, 7)}>
            <button
              type="button"
              class="mh"
              class:picked={shown === m.key}
              disabled={m.secs <= 0}
              tabindex={shown === m.key ? 0 : -1}
              aria-pressed={picked === m.key}
              onclick={() => (picked = picked === m.key ? null : m.key)}
              onfocus={() => byKeys() && (picked = m.key)}
              ><span class="cap">{$fmtDate(keyDate(m.key), { month: "short" })}</span>{#if m.secs > 0}<span
                  class="h">{shortHours(m.secs, true)}</span
                >{/if}</button
            >
            <div class="g">
              {#each { length: m.lead } as _, i (i)}<i class="out"></i>{/each}
              {#each m.days as c (c.key)}
                {#if c.out}
                  <i class="ahead"></i>
                {:else}
                  <button
                    type="button"
                    class="l{c.level}"
                    class:today={c.key === todayKey}
                    class:picked={shown === c.key}
                    tabindex={shown === c.key ? 0 : -1}
                    aria-label="{dayText(c.key)} · {c.secs > 0 ? shortHours(c.secs) : '—'}"
                    data-tip="{dayText(c.key)} · {c.secs > 0 ? shortHours(c.secs) : '—'}"
                    aria-pressed={picked === c.key}
                    onclick={() => (picked = picked === c.key ? null : c.key)}
                    onfocus={() => byKeys() && (picked = c.key)}
                  ></button>
                {/if}
              {/each}
            </div>
          </div>
        {/each}
      </div>
      <div class="cx-calfoot">
        <span class="said" aria-live="polite">
          {#if pickedDay}
            <b class="cap">{pickText(pickedDay.key)}</b>
            {#if pickedDay.total <= 0}
              · {$_("wrapped.day_not_played")}
            {:else}
              · {shortHours(pickedDay.total)}
              {#if pickedDay.games.length === 0}
                {#if !pickedDay.month}· {$_("wrapped.day_no_breakdown")}{/if}
              {:else}
                {#each pickedDay.games.slice(0, 4) as [slug, secs] (slug)}
                  <button
                    type="button"
                    class="chip"
                    disabled={!inCollection.has(slug)}
                    data-tip={inCollection.has(slug) ? $_("tip.open_game") : undefined}
                    onclick={() => openGame(slug, "stats")}>{$gameTitle(slug)} <em>{shortHours(secs)}</em></button
                  >
                {/each}
                {#if pickedDay.games.length > 4}<span class="chip">+{pickedDay.games.length - 4}</span>{/if}
              {/if}
            {/if}
          {/if}
        </span>
        <span class="legend"
          >{$_("wrapped.less")}<i class="l0"></i><i class="l1"></i><i class="l2"></i><i class="l3"></i><i class="l4"
          ></i>{$_("wrapped.more")}</span
        >
      </div>

    </section>
  {/if}

  {#if loaded && rest.length > 0}
    <section class="cx-row cx-stcard">
      <h2 class="rt">{$_("console.stats_rest")}</h2>
      <div class="cx-strest">
        {#each allRows ? rest : rest.slice(0, ROWS) as g, i (g.slug)}{@render game(g, PODIUM + 1 + i)}{/each}
      </div>
      {#if rest.length > ROWS && !allRows}
        <button type="button" class="cx-btn" onclick={() => (allRows = true)}
          >{$_("console.logs_more", { values: { count: rest.length - ROWS } })}</button
        >
      {/if}
    </section>
  {/if}
</div>

{#if showCard && summary}
  <WrappedCard
    {year}
    daysByKey={summary.days}
    dailyByGame={summary.daily_by_game ?? {}}
    appIdBySlug={appIds}
    nameBySlug={{ ...names, ...$customNames }}
    sessionName={$cloud.account?.display_name ?? $cloud.account?.email ?? ""}
    sessionAvatar={$cloud.account?.avatar_url ?? null}
    totalGames={tracked.length}
    hoardedBytes={hoarded}
    onClose={() => (showCard = false)}
  />
{/if}
