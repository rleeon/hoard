<script lang="ts">
  /**
   * The console shell: one screen that reads from the sofa as well as from the
   * desk, driven by a controller, the arrows or the mouse alike. Sections on
   * top, what the buttons do at the bottom, and in between the Collection (the
   * games on the left, the chosen one's page on the right), Stats or Settings,
   * or Plans, opened from the account and not a section of its own, and a
   * save's history, opened from its game's page. Behind all of it, the
   * chosen game's art (`Stage.svelte`).
   */
  import { router } from "svelte-spa-router";
  import "./console.css";
  import TopBar from "./TopBar.svelte";
  import HintBar from "./HintBar.svelte";
  import Collection from "./collection/Collection.svelte";
  import Settings from "./settings/Settings.svelte";
  import Stats from "./stats/Stats.svelte";
  import Plans from "./plans/Plans.svelte";
  import History from "./history/History.svelte";
  import Keyboard from "./Keyboard.svelte";
  import Stage from "./Stage.svelte";
  import SwitchDock from "./SwitchDock.svelte";

  // The page with every state a game can show (`dev/States.svelte`), in dev
  // builds only. A constant rather than a test in the markup: the build turns
  // it into `null` and the import, and the page with it, are gone.
  const statesPage = import.meta.env.DEV ? () => import("./dev/States.svelte") : null;

  const historyOf = $derived(
    router.location.startsWith("/history/") ? decodeURIComponent(router.location.slice("/history/".length)) : null,
  );
</script>

<div class="cx">
  <Stage />
  <div class="cx-app">
    <TopBar />
    {#if router.location.startsWith("/preferences")}
      <Settings />
    {:else if router.location.startsWith("/stats")}
      <Stats />
    {:else if router.location.startsWith("/plans")}
      <Plans />
    {:else if statesPage && router.location.startsWith("/states")}
      {#await statesPage() then m}<m.default />{/await}
    {:else if historyOf}
      {#key historyOf}<History saveId={historyOf} />{/key}
    {:else}
      <Collection />
    {/if}
    <HintBar />
  </div>
  <SwitchDock />
</div>
<Keyboard />
