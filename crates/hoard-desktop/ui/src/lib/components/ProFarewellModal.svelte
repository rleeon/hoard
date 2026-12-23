<script lang="ts">
  /**
   * The Pro farewell. It appears once, in the middle of the application, the first
   * time the cancellation is seen: either a scheduled downgrade (`cancel_at`, still
   * on Pro) or the account already fallen to Free without our having seen the
   * cancellation (see `stores/planEvents.ts`).
   *
   * It carries the *free up space* picker inside it on purpose. Cancelling is not
   * paperwork: storage drops to 2 GB and whatever does not fit gets archived. That
   * number is not in the user's head on the day they cancel, and it is in the
   * application's, so here it is shown **with their games and their bytes**,
   * measured against the limit they are falling to and not the one they still have.
   * They can pick now what goes into the black box, or go back to Pro and not have
   * to pick anything.
   *
   * What it does **not** do is hide the good half: the unlimited devices are theirs
   * for life, and that is said right at the top.
   */
  import { _ } from "svelte-i18n";
  import { Infinity as InfinityIcon, HardDrive, Archive, ExternalLink } from "@lucide/svelte";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import HeartsMark from "./HeartsMark.svelte";
  import LiberateStoragePanel from "./LiberateStoragePanel.svelte";
  import {
    archiveSaveCloud,
    cloud,
    openBillingPortal,
    refreshCloud,
  } from "../stores/cloud";
  import { toastError, toastSuccess } from "../stores/toasts";
  import { formatBytes, fmtDate } from "../utils/format";
  import { get } from "svelte/store";
  import { debugPlanPreview } from "../stores/debug";

  type Props = {
    open: boolean;
    onClose: () => void;
  };

  let { open, onClose }: Props = $props();

  /** Lo que da el plan Free hoy (`cloud/plans.rs`). Es el suelo al que cae una
   *  cuenta que cancela, y el que se usa mientras el servidor no diga otra cosa
   *  con `pending_storage_limit_bytes`. */
  const FREE_STORAGE_BYTES = 2 * 1024 * 1024 * 1024;

  const account = $derived($cloud.account);

  /** The limit the account is heading for, not the one it has. During the grace
   *  window the server still applies the larger one, so measuring with
   *  `storage_limit_bytes` would say "it all fits" on exactly the day the decision
   *  has to be made. */
  const targetLimit = $derived.by(() => {
    const pending = account?.pending_storage_limit_bytes ?? null;
    if (pending != null && pending > 0) return pending;
    if (account?.plan === "pro") return FREE_STORAGE_BYTES;
    const current = account?.storage_limit_bytes ?? 0;
    return current > 0 ? current : FREE_STORAGE_BYTES;
  });

  const used = $derived(account?.storage_used_bytes ?? 0);
  const overBytes = $derived(Math.max(0, used - targetLimit));

  /** When the cut lands. The server sends the exact date during the grace window;
   *  failing that, the scheduled downgrade's. */
  const changeDate = $derived.by(() => {
    const raw = account?.storage_limit_change_at ?? account?.cancel_at ?? null;
    if (!raw) return null;
    const d = new Date(raw);
    return Number.isNaN(d.getTime())
      ? null
      : $fmtDate(d, {
          year: "numeric",
          month: "long",
          day: "numeric",
        });
  });

  let busy = $state(false);
  let selected = $state<Set<string>>(new Set());
  let reloadKey = $state(0);

  async function archiveSelected() {
    // Opened from the debug panel over an account that never left Pro: it
    // must not archive anything for real.
    if (get(debugPlanPreview)) return onClose();
    const ids = [...selected];
    if (ids.length === 0 || busy) return;
    busy = true;
    try {
      for (const id of ids) {
        await archiveSaveCloud(id);
      }
      toastSuccess($_("liberate.done"));
      await refreshCloud().catch(() => {});
      reloadKey += 1; // relee el panel con las cifras nuevas
    } catch (e) {
      toastError(String(e));
    } finally {
      busy = false;
    }
  }

  async function manageBilling() {
    try {
      await openBillingPortal();
    } catch (e) {
      toastError(String(e));
    }
  }
</script>

<Modal
  {open}
  title={$_("pro_farewell.title")}
  dismissible={!busy}
  scrollBody
  onClose={busy ? () => {} : onClose}
>
  <div class="cx-mstack">
    <!-- The broken hearts stay: the goodbye is the one moment that earns a
         picture, and without it the card reads like any other dialog. -->
    <div class="flex flex-col items-center gap-[calc(var(--u)*12)] pb-[calc(var(--u)*6)] text-center">
      <HeartsMark broken width={172} />
      <p class="max-w-[calc(var(--u)*420)]">{$_("pro_farewell.subtitle")}</p>
    </div>

    <!-- What stays goes first: it is true and it is theirs. -->
    <div class="cx-row">
      <div class="min-w-0 flex-1">
        <div class="rt flex items-center gap-[calc(var(--u)*8)]">
          <InfinityIcon size="1.05em" class="shrink-0" />{$_("pro_farewell.keep_title")}
        </div>
        <div class="rd">{$_("pro_farewell.keep_body")}</div>
      </div>
    </div>

    <!-- What goes. -->
    <div class="cx-row">
      <div class="min-w-0 flex-1">
        <div class="rt flex items-center gap-[calc(var(--u)*8)]">
          <HardDrive size="1.05em" class="shrink-0" />
          {$_("pro_farewell.storage_title", {
            values: { size: formatBytes(targetLimit) },
          })}
        </div>
        <div class="rd">
          {changeDate
            ? $_("pro_farewell.storage_body_on", {
                values: { date: changeDate, used: formatBytes(used) },
              })
            : $_("pro_farewell.storage_body", {
                values: { used: formatBytes(used) },
              })}
        </div>
        <div class="cx-meter !w-full {overBytes > 0 ? 'bad' : ''}">
          <i style:width="{targetLimit > 0 ? Math.min(100, (used / targetLimit) * 100) : 0}%"></i>
        </div>
      </div>
    </div>

    {#if overBytes > 0}
      <!-- The app's own "Free up space" picker, measured against the limit
           the account is about to drop to. -->
      <div class="cx-row danger cx-notice">
        <div class="min-w-0 flex-1">
          <div class="rt">{$_("pro_farewell.over_title")}</div>
          <div class="rd">
            {$_("pro_farewell.over_body", {
              values: {
                used: formatBytes(used),
                limit: formatBytes(targetLimit),
                over: formatBytes(overBytes),
              },
            })}
          </div>
        </div>
      </div>

      <LiberateStoragePanel
        {open}
        {busy}
        {reloadKey}
        limitOverride={targetLimit}
        bind:selected
      />

      <Button
        variant="danger"
        class="self-end"
        onclick={archiveSelected}
        disabled={busy || selected.size === 0}
      >
        <Archive size="1.05em" />
        {busy
          ? $_("liberate.archiving")
          : $_("liberate.continue_n", { values: { count: selected.size } })}
      </Button>

      <p class="note">{$_("liberate.explain_archive")}</p>
    {:else}
      <p class="note">
        {$_("pro_farewell.fits", {
          values: { used: formatBytes(used), limit: formatBytes(targetLimit) },
        })}
      </p>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={onClose} disabled={busy}>
      {$_("pro_farewell.back")}
    </Button>
    <Button onclick={manageBilling} disabled={busy}>
      <ExternalLink size="1.05em" />
      {$_("account.manage_billing")}
    </Button>
  {/snippet}
</Modal>
