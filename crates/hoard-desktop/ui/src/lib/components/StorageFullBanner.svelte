<script lang="ts">
  /**
   * Persistent "the account is full, uploads are parked" card.
   *
   * The same message the ActivityFeed shows as a `backup_quota_full` row,
   * except the feed is a *scrolling log the user can hide*, so the one fact
   * that stops Hoard from doing its job used to scroll away (or never show up
   * at all if the panel was closed). This is the state version of it: it stays
   * on screen for as long as the account is over its limit, and disappears on
   * its own the moment the next account refresh says there's room again.
   *
   * Deliberately not dismissible: nothing is being backed up while it's up, so
   * a dismissed banner would just recreate the invisible-failure it exists to
   * fix. The way out (`Liberar espacio`) is right on the card.
   */
  import { _ } from "svelte-i18n";
  import { fly } from "svelte/transition";
  import { HardDrive } from "@lucide/svelte";

  import { storageBlock } from "../stores/live";
  import { openLiberate } from "../stores/liberate";
  import { formatBytes } from "../utils/format";
</script>

{#if $storageBlock}
  <!-- The live activity card's look, with its red edge: nothing is backed up
       until this clears. -->
  <div
    class="cx cx-feed bad pointer-events-auto"
    role="status"
    aria-live="polite"
    transition:fly={{ y: 12, duration: 180 }}
  >
    <div class="row bad banner">
      <span class="ic" aria-hidden="true"><HardDrive size="1.05em" /></span>
      <div class="min-w-0 flex-1">
        <p>
          {$_("activity.backup_quota_full", {
            values: {
              used: formatBytes($storageBlock.used),
              limit: formatBytes($storageBlock.limit),
            },
          })}
        </p>
        <button type="button" class="cx-btn danger mt-[calc(var(--u)*10)]" onclick={openLiberate}>
          {$_("liberate.cta")}
        </button>
      </div>
    </div>
  </div>
{/if}
