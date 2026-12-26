<script lang="ts">
  /**
   * When this game is played: hours per month, the days of the week, and four
   * facts. Every device's hours, as on the Stats page, with how much of it was
   * on this one; this device's alone while the server has not answered, or
   * when the hours are not shared.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";

  import type { PlaytimeSummary } from "../../lib/api";
  import { fmtDate, fmtNumber } from "../../lib/utils/format";
  import { allHours, askAllHours } from "../allHours";
  import RunAndRecord from "../stats/RunAndRecord.svelte";
  import { gameDays, lastMonths, standing, weekdays } from "./gameStats";
  import { shortHours } from "./model";

  let {
    slug,
    playtime,
    seconds,
    now,
  }: {
    slug: string;
    /** This device's. */
    playtime: PlaytimeSummary | null;
    seconds: number;
    now: number;
  } = $props();

  const shared = $derived($allHours);
  onMount(() => void askAllHours());

  // A total under what this device counted alone is a server still behind, or
  // one with nothing of this game: this device's hours say more.
  const everywhere = $derived((shared?.by_game[slug] ?? 0) >= seconds && shared != null);
  const from = $derived(everywhere ? shared : playtime);
  const total = $derived(everywhere ? shared!.by_game[slug] : seconds);
  // Under a minute apart is the last minute not sent yet, not another device.
  const elsewhere = $derived(everywhere && total - seconds >= 60);

  const today = $derived(new Date(now));
  const days = $derived(gameDays(from, slug));
  const played = $derived(Object.keys(days).length);
  const months = $derived(lastMonths(days, today));
  const monthPeak = $derived(Math.max(1, ...months.map((m) => m.secs)));
  const year = $derived(months.reduce((n, m) => n + m.secs, 0));
  const week = $derived(weekdays(days));
  const weekPeak = $derived(Math.max(1, ...week));
  const place = $derived(standing(from, slug));

  /** 1 January 2024 was a Monday. */
  const weekday = (i: number, weekday: "narrow" | "long") => $fmtDate(new Date(2024, 0, 1 + i), { weekday });
</script>

{#if played > 0}
  <div class="cx-gs">
    <div class="cx-row">
      <div class="rt">{$_("console.stats_months")}</div>
      <div class="rd">{$_("console.stats_months_desc", { values: { time: shortHours(year) } })}</div>
      <div class="cx-gsbars">
        {#each months as m (m.month.getTime())}
          <div class="col" class:top={m.secs === monthPeak}>
            <div class="bar">
              <i style:height="{(m.secs / monthPeak) * 100}%"
                >{#if m.secs > 0}<em>{shortHours(m.secs, true)}</em>{/if}</i
              >
            </div>
            <span>{$fmtDate(m.month, { month: "short" })}</span>
          </div>
        {/each}
      </div>
    </div>
    <div class="cx-row">
      <div class="rt">{$_("console.stats_weekdays")}</div>
      <div class="rd">
        {$_("console.stats_weekdays_desc", { values: { day: weekday(week.indexOf(weekPeak), "long") } })}
      </div>
      <div class="cx-gsbars">
        {#each week as secs, i (i)}
          <div class="col" class:top={secs === weekPeak}>
            <div class="bar">
              <i style:height="{(secs / weekPeak) * 100}%"
                >{#if secs > 0}<em>{shortHours(secs, true)}</em>{/if}</i
              >
            </div>
            <span>{weekday(i, "narrow")}</span>
          </div>
        {/each}
      </div>
    </div>
  </div>
{/if}
<div class="cx-gsfacts">
  <div>
    <div class="k">{$_("console.total_time")}</div>
    <div class="v">{shortHours(total)}</div>
    {#if played > 0}<div class="s">{$_("console.stats_days_played", { values: { count: played } })}</div>{/if}
    {#if elsewhere}<div class="s">{$_("console.stats_here", { values: { time: shortHours(seconds) } })}</div>{/if}
  </div>
  <RunAndRecord {days} {today} />
  {#if place}
    <div>
      <div class="k">{$_("console.stats_rank_title")}</div>
      <div class="v">{$_("console.stats_rank", { values: { n: place.rank } })}</div>
      <div class="s">
        {$_("console.stats_share", {
          values: { share: $fmtNumber(place.share, { style: "percent", maximumFractionDigits: place.share < 0.1 ? 1 : 0 }) },
        })}
      </div>
    </div>
  {/if}
</div>
