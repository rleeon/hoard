<script lang="ts">
  /**
   * The sign-in the server turned away: this account has all the devices its
   * plan covers and this machine is not one of them.
   *
   * A screen of the welcome and not a dialog: it lands on the welcome's sign-in
   * step, the sign-in did not happen, and what is left is a choice between two
   * ways out, drawn like the two of `Choose`. Over Settings › Account it covers
   * the window the same way, and Back uncovers whatever was there. Unlinking
   * lives on the website: the app cannot list the devices of an account it is
   * not signed into.
   */
  import { _ } from "svelte-i18n";
  import { Infinity as Unlimited, MonitorX } from "@lucide/svelte";
  import { navPopup } from "../../lib/actions/spatialNav";
  import { openWebAccount } from "../../lib/stores/cloud";
  import { openPricing } from "../../lib/stores/telemetry";
  import { portal } from "../portal";
  import SetupShell from "./SetupShell.svelte";

  type Props = {
    open: boolean;
    /** Devices the account has, counting the one that was refused. */
    used: number;
    /** What the plan covers. */
    limit: number;
    /** `"free"` / `"pro"`, to word the plan line. */
    plan: string;
    onClose: () => void;
  };

  let { open, used, limit, plan, onClose }: Props = $props();

  // `used` arrives counting the machine the server registered while answering,
  // which we then handed back. What the user has is one less.
  const linked = $derived(Math.max(used - 1, limit));

  // Closed on the way out, so coming back from the browser lands on the
  // sign-in button again.
  function unlink() {
    void openWebAccount();
    onClose();
  }

  function upgrade() {
    onClose();
    openPricing("devices");
  }
</script>

{#if open}
  <div use:portal>
    <div class="cx-takeover" use:navPopup={onClose}>
      <SetupShell
        title={$_("devices.limit_title")}
        lead={$_("devices.limit_body", {
          values: { plan: plan === "pro" ? "Pro" : "Free", limit, linked },
        })}
        note={plan === "pro" ? undefined : $_("devices.limit_why")}
        onBack={onClose}
      >
        <div class="cx-picks">
          <button type="button" class="cx-pick" data-nav-start={plan === "pro" ? "" : undefined} onclick={unlink}>
            <MonitorX size="1.6em" />
            <b>{$_("devices.limit_unlink")}</b>
            <span>{$_("devices.limit_unlink_desc")}</span>
          </button>
          {#if plan !== "pro"}
            <!-- The pad lands on Pro first: the one way out that needs no other machine given up. -->
            <button type="button" class="cx-pick" data-nav-start onclick={upgrade}>
              <Unlimited size="1.6em" />
              <b>{$_("devices.limit_upgrade")}</b>
              <span>{$_("devices.limit_pro_desc")}</span>
            </button>
          {/if}
        </div>
      </SetupShell>
    </div>
  </div>
{/if}
