<script lang="ts">
  /**
   * Blocking screen shown when the signed-in cloud account is scheduled for
   * deletion (`$cloud.account.deleted_at` is set). The account is frozen
   * server-side during its 30-day grace, every data route 403s, so we replace
   * the whole app with this until the user either reactivates or signs out.
   *
   * Reactivate cancels the pending delete; sign out just drops the local
   * session. There is no dismiss: the app behind is non-functional while
   * frozen. The days left lead, large: a date reads as far away, a number of
   * days does not (his pick, 14-12-2026).
   */
  import { _ } from "svelte-i18n";
  import { LogOut, Loader2 } from "@lucide/svelte";
  import { cloud, reactivateCloudAccount, logoutCloud } from "../stores/cloud";
  import { navPopup } from "../actions/spatialNav";
  import { portal } from "../../console/portal";
  import Glyph from "../../console/Glyph.svelte";
  import { toastError } from "../stores/toasts";
  import { fmtDate } from "../utils/format";
  import { cloudOverrides, endDeletedPreview } from "../stores/debug";

  let busy = $state(false);

  // Painted from the debug panel over a live account: the buttons only end
  // the preview. The real ones would sign out, or ask the server to
  // reactivate an account that was never deleted.
  const preview = $derived(!!$cloudOverrides?.deleted_at);

  const purgesAt = $derived($cloud.account?.purges_at ?? null);
  const purgeDate = $derived(
    purgesAt
      ? $fmtDate(purgesAt, {
          year: "numeric",
          month: "long",
          day: "numeric",
        })
      : null,
  );

  /** Whole days until the purge, counting today's part as one. */
  const daysLeft = $derived.by(() => {
    if (!purgesAt) return null;
    const ms = new Date(purgesAt).getTime() - Date.now();
    return Number.isFinite(ms) ? Math.max(0, Math.ceil(ms / 86_400_000)) : null;
  });

  async function reactivate() {
    if (preview) return endDeletedPreview();
    if (busy) return;
    busy = true;
    try {
      await reactivateCloudAccount();
    } catch (e) {
      toastError($_("account_deleted.reactivate_error", { values: { error: String(e) } }));
    } finally {
      busy = false;
    }
  }

  async function signOut() {
    if (preview) return endDeletedPreview();
    if (busy) return;
    busy = true;
    try {
      await logoutCloud();
    } catch (e) {
      toastError(String(e));
    } finally {
      busy = false;
    }
  }
</script>

<div use:portal>
  <div
    class="cx cx-gate warn"
    role="dialog"
    aria-modal="true"
    aria-label={$_("account_deleted.title")}
    tabindex="-1"
    use:navPopup={() => preview && endDeletedPreview()}
  >
    <div class="in">
      {#if daysLeft !== null}
        <div class="count">
          <b>{daysLeft}</b><span>{$_("account_deleted.days_unit", { values: { count: daysLeft } })}</span>
        </div>
        <h1>{$_("account_deleted.countdown")}</h1>
      {:else}
        <h1>{$_("account_deleted.title")}</h1>
      {/if}
      <p>
        {#if purgeDate}
          {$_("account_deleted.body", { values: { date: purgeDate } })}
        {:else}
          {$_("account_deleted.body_no_date")}
        {/if}
      </p>
      <p class="hint">{$_("account_deleted.hint")}</p>
      <div class="acts">
        <button type="button" class="cx-btn muted" onclick={signOut} disabled={busy}
          ><LogOut size="1.05em" />{$_("account_deleted.sign_out")}</button
        >
        <button type="button" class="cx-btn" data-nav-start onclick={reactivate} disabled={busy}
          >{#if busy}<Loader2 size="1.05em" class="animate-spin" />{:else}<Glyph btn="a" />{/if}{busy
            ? $_("account_deleted.reactivating")
            : $_("account_deleted.reactivate")}</button
        >
      </div>
    </div>
  </div>
</div>
