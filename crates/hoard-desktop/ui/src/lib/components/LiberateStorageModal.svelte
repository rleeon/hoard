<script lang="ts">
  /**
   * The "free up space" dialog, the black box's escape hatch.
   *
   * Shown when the account's live saves exceed the plan limit and purging old
   * versions can't bring them under (the Pro-to-Free case). It lists the games by
   * weight and offers three ways out:
   *   - green, top: upgrade to Pro (nothing gets archived)
   *   - black, bottom left: download the saves first (reuses the account export)
   *   - red, bottom right: continue and archive the ticked games. Archiving frees
   *                       the quota now, freezes the cloud copy for 7 days
   *                       (downloadable), then it's purged. The LOCAL save is
   *                       never touched and it's reversible by reactivating
   *                       after upgrading.
   *
   * The body (the list, the checkboxes and the meter) lives in
   * {@link LiberateStoragePanel}, because the Pro farewell shows the same thing
   * measured against a different limit. What is left here are the ways out.
   */
  import { _ } from "svelte-i18n";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import LiberateStoragePanel from "./LiberateStoragePanel.svelte";
  import { Download, Archive } from "@lucide/svelte";
  import { archiveSaveCloud } from "../stores/cloud";
  import { toastError, toastSuccess } from "../stores/toasts";
  import { openPricing, track } from "../stores/telemetry";

  type Props = {
    open: boolean;
    onClose: () => void;
    /** Reuse the Account page's export flow to grab a copy first. */
    onDownload: () => void;
    /** Called after a successful archive so the parent can refresh the account
     *  (storage bar / status). */
    onDone: () => void;
  };

  let { open, onClose, onDownload, onDone }: Props = $props();

  // It opens on every upload that bounces off a full account; the server keeps
  // one of these a day.
  $effect(() => {
    if (open) track("upsell.shown", { modal: "storage" });
  });

  let busy = $state(false);
  let selected = $state<Set<string>>(new Set());

  async function handleContinue() {
    const ids = [...selected];
    if (ids.length === 0) {
      onClose();
      return;
    }
    busy = true;
    try {
      for (const id of ids) {
        await archiveSaveCloud(id);
      }
      toastSuccess($_("liberate.done"));
      onDone();
      onClose();
    } catch (e) {
      toastError(String(e));
    } finally {
      busy = false;
    }
  }

  // To the app's pricing page, whose Continue opens the payment. An earlier
  // in-app plans screen was dropped because its prices and limits drifted from
  // the real ones; this one reads `lib/plans.ts`, which has to follow the server.
  function goPro() {
    onClose();
    openPricing("storage");
  }
</script>

<Modal
  {open}
  title={$_("liberate.title")}
  description={$_("liberate.intro")}
  dismissible={!busy}
  onClose={busy ? () => {} : onClose}
  scrollBody
>
  <div class="cx-mstack">
    <!-- The price beside the button: it used to say "upgrade" and nothing
         else, so the only way to learn what Pro costs was a browser. -->
    <div class="cx-row">
      <div class="min-w-0 flex-1">
        <div class="rt">{$_("liberate.pro")}</div>
        <div class="rd">{$_("pro_trust.price")}</div>
      </div>
      <div class="rc">
        <Button onclick={goPro} disabled={busy}>{$_("liberate.pro")}</Button>
      </div>
    </div>

    <LiberateStoragePanel {open} {busy} bind:selected />

    <p class="note">{$_("liberate.explain_archive")}</p>
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={onDownload} disabled={busy}>
      <Download size="1.05em" />
      {$_("liberate.download")}
    </Button>
    <span class="flex-1"></span>
    <Button variant="danger" onclick={handleContinue} disabled={busy || selected.size === 0}>
      <Archive size="1.05em" />
      {busy
        ? $_("liberate.archiving")
        : $_("liberate.continue_n", { values: { count: selected.size } })}
    </Button>
  {/snippet}
</Modal>
