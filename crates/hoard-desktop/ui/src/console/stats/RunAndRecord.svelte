<script lang="ts">
  /**
   * Two of the facts about a set of days: the longest streak and the day with
   * the most hours. A game's Stats tab gives it that game's days, the Stats
   * page a year's, so both say it with the same words.
   */
  import { _, locale } from "svelte-i18n";
  import { fmtDate, intlLocale } from "../../lib/utils/format";
  import { bestRun, currentRun, dayDate, record, type Days } from "../collection/gameStats";
  import { shortHours } from "../collection/model";

  let { days, today }: { days: Days; today: Date } = $props();

  const run = $derived(bestRun(days));
  const going = $derived(currentRun(days, today));
  const best = $derived(record(days));

  const dated = (key: string): Intl.DateTimeFormatOptions => ({
    day: "numeric",
    month: "short",
    ...(dayDate(key).getFullYear() === today.getFullYear() ? {} : { year: "numeric" }),
  });
  const runDates = $derived(
    !run
      ? ""
      : run.days === 1
        ? $fmtDate(dayDate(run.from), dated(run.from))
        : new Intl.DateTimeFormat(intlLocale($locale), dated(run.from)).formatRange(dayDate(run.from), dayDate(run.to)),
  );
</script>

{#if run}
  <div>
    <div class="k">{$_("console.stats_run")}</div>
    <div class="v">{$_("console.stats_n_days", { values: { count: run.days } })}</div>
    <div class="s">{runDates}</div>
    {#if going && going.days > 1}
      <div class="s">
        {going.from === run.from
          ? $_("console.stats_run_on")
          : $_("console.stats_run_now", { values: { count: going.days } })}
      </div>
    {/if}
  </div>
{/if}
{#if best}
  <div>
    <div class="k">{$_("console.stats_record")}</div>
    <div class="v">{shortHours(best.secs)}</div>
    <div class="s">{$fmtDate(dayDate(best.key), dated(best.key))}</div>
  </div>
{/if}
