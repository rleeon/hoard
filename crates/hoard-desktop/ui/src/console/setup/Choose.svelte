<script lang="ts">
  /** Where the saves go: Hoard One, or a server of your own. */
  import { push } from "svelte-spa-router";
  import { Cloud, Server } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import { saveStep } from "../../lib/stores/onboarding";
  import SetupShell from "./SetupShell.svelte";

  async function selfHost() {
    await saveStep("server");
    push("/onboarding/server");
  }

  // Hoard One goes through the terms, which own the sign-in.
  async function hoardOne() {
    await saveStep("terms");
    push("/onboarding/terms");
  }
</script>

<SetupShell
  step="choose"
  title={$_("choose.title")}
  lead={$_("choose.subtitle")}
  onBack={() => push("/onboarding/language")}
>
  <div class="cx-picks">
    <button type="button" class="cx-pick" onclick={selfHost}>
      <Server size="1.6em" />
      <b>{$_("choose.selfhost_title")}</b>
      <span>{$_("choose.selfhost_desc")}</span>
    </button>
    <!-- The pad lands here first: Hoard One is the way most people go. -->
    <button type="button" class="cx-pick" data-nav-start onclick={hoardOne}>
      <Cloud size="1.6em" />
      <b>{$_("choose.cloud_title")}</b>
      <span>{$_("choose.cloud_desc")}</span>
    </button>
  </div>
</SetupShell>
