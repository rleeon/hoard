<script lang="ts">
  /**
   * Third step: what "Default" means for the games Steam Cloud keeps too. Both
   * comes picked, the one that leaves no game with fewer copies than it had.
   * Settings › Sync has the same choice, and each game can have its own.
   */
  import { onMount } from "svelte";
  import { push } from "svelte-spa-router";
  import { ArrowRight, Cloud, Layers } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import type { SteamSaves } from "../../lib/api";
  import { saveStep } from "../../lib/stores/onboarding";
  import { hydratePrefs, prefs } from "../../lib/stores/prefs";
  import { setSteamGames } from "../settings/steamGames";
  import SetupShell from "./SetupShell.svelte";

  onMount(() => void hydratePrefs());

  const picked = $derived<SteamSaves>($prefs?.steam_games ?? "both");

  const OPTIONS = [
    { keep: "both", icon: Layers, title: "console.steam_cloud_both", desc: "onboarding.steam_both_desc" },
    { keep: "steam", icon: Cloud, title: "console.steam_cloud_steam", desc: "onboarding.steam_only_desc" },
  ] as const;

  async function next() {
    await saveStep("choose");
    push("/onboarding/choose");
  }
</script>

<SetupShell
  step="steam"
  title={$_("onboarding.steam_title")}
  lead={$_("onboarding.steam_subtitle")}
  note={$_("onboarding.steam_note")}
  onBack={() => push("/onboarding/age")}
>
  {#each OPTIONS as o (o.keep)}
    <button
      type="button"
      class="cx-choice"
      aria-pressed={picked === o.keep}
      data-nav-start={picked === o.keep ? "" : undefined}
      onclick={() => void setSteamGames(o.keep)}
    >
      <o.icon size="1.3em" />
      <span class="side">
        <span class="rt">{$_(o.title)}</span>
        <span class="rd">{$_(o.desc)}</span>
      </span>
    </button>
  {/each}
  <div class="cx-stepacts">
    <button type="button" class="cx-btn" onclick={next}
      >{$_("common.continue")}<ArrowRight size="1.05em" /></button
    >
  </div>
</SetupShell>
