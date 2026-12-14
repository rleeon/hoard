<script lang="ts">
  /**
   * "Your year of Pro is running out." Shown on the same days as the emails,
   * from 25 days before the year ends to the end of the month of Pro after it.
   *
   * Unlike the storage card this one can be put away: nothing has stopped,
   * the account is still Pro. Putting it away lasts until the next reminder.
   */
  import { _ } from "svelte-i18n";
  import { fly } from "svelte/transition";
  import { CalendarClock, X } from "@lucide/svelte";

  import { openUpgradePage } from "../stores/cloud";
  import { dismissPassReminder, passReminder } from "../stores/pass";
  import { fmtDate } from "../utils/format";

  let opening = $state(false);

  const day = (iso: string) =>
    $fmtDate(iso, { year: "numeric", month: "long", day: "numeric" });

  // Same lock as the pricing page: creating the checkout takes a second or
  // two, and every extra click is another checkout.
  async function buy() {
    if (opening) return;
    opening = true;
    try {
      await openUpgradePage("pro", "once");
    } finally {
      opening = false;
    }
  }
</script>

{#if $passReminder}
  {@const p = $passReminder}
  <div
    class="cx cx-feed pointer-events-auto"
    role="status"
    aria-live="polite"
    transition:fly={{ y: 12, duration: 180 }}
  >
    <div class="row warn banner">
      <span class="ic" aria-hidden="true"><CalendarClock size="1.05em" /></span>
      <div class="min-w-0 flex-1">
        <p>
          {#if p.phase === "ending"}
            {$_("pass.ending", {
              values: { days: p.daysLeft, end: day(p.yearEnds), until: day(p.proUntil) },
            })}
          {:else}
            {$_("pass.grace", {
              values: { days: p.daysLeft, end: day(p.yearEnds), until: day(p.proUntil) },
            })}
          {/if}
        </p>
        <button type="button" class="cx-btn mt-[calc(var(--u)*10)]" disabled={opening} onclick={buy}>
          {$_("pass.buy")}
        </button>
      </div>
      <button
        type="button"
        class="cx-ico -mr-[calc(var(--u)*4)] -mt-[calc(var(--u)*4)]"
        aria-label={$_("common.close")}
        onclick={() => dismissPassReminder(p.key)}
      >
        <X size="1em" />
      </button>
    </div>
  </div>
{/if}
