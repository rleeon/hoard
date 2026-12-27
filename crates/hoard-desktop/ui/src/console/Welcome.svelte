<script module lang="ts">
  /** It has been on screen since the app started. */
  let opened = false;
</script>

<script lang="ts">
  /**
   * The welcome window of 2.0, over the app and once per machine: thanks, what is new,
   * the three models and what they send while they learn. `App.svelte` decides when it
   * opens and with which pages (`welcome20.ts`).
   *
   * A click outside does not close it, unlike the console's dialogs: it comes up with
   * the app, and the click that brings the window forward would take it away unread.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { navPopup } from "../lib/actions/spatialNav";
  import { AI_NAMES, aiStatus } from "../lib/stores/aiModels";
  import { coverSize, coverUrl } from "../lib/stores/covers";
  import { prefs } from "../lib/stores/prefs";
  import { portal } from "./portal";
  import { openSettings } from "./settings/open";
  import { inSeason, WALL, welcomeArt, type WelcomePage } from "./welcome";

  let {
    pages,
    startAt = 0,
    asked = false,
    onClose,
    onBack,
  }: {
    pages: WelcomePage[];
    /** The page to open on: the one B closed it from by mistake, or the first that
     *  is new to them. */
    startAt?: number;
    /** Opened from About: somebody is waiting for it. */
    asked?: boolean;
    /** `told`: the page about what the models send has been on screen. */
    onClose: (told: boolean) => void;
    /** Closed with B or Escape, from the page `at`. */
    onBack: (told: boolean, at: number) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let at = $state(startAt);
  const page = $derived(pages[at]);
  const last = $derived(at === pages.length - 1);
  let told = false;
  $effect(() => {
    if (ready && page === "diagnostics") told = true;
  });
  $effect(() => {
    if (ready) opened = true;
  });

  // Opened once the first picture can be drawn, and without it if that takes long.
  // Brought back after B closed it, at once: the wait is over by then, and a
  // window that takes two seconds to return looks like it did not.
  // svelte-ignore state_referenced_locally
  let ready = $state(opened || asked);
  let art = $state<string[]>([]);
  let wall = $state<(string | null)[]>(WALL.map(() => null));
  /** Ariadne is told apart: she starts watching, or already deciding on a test build. */
  let watching = $state(false);
  const OPEN_ANYWAY_MS = 2500;

  onMount(() => {
    void aiStatus().then((s) => (watching = s?.saves_mode === "judge"));
    const anyway = setTimeout(() => (ready = true), OPEN_ANYWAY_MS);
    void welcomeArt((url) => {
      art.push(url);
      ready = true;
    });
    if (pages.includes("news")) {
      // A tile is two fifths of the window high, which is 580 of the 800 the console
      // is laid out in.
      const size = coverSize(window.innerHeight * 0.29 * window.devicePixelRatio);
      WALL.forEach((id, i) => void coverUrl(String(id), size).then((url) => (wall[i] = url)));
    }
    return () => clearTimeout(anyway);
  });

  const pictured = $derived<WelcomePage[]>(pages.filter((p) => p !== "news"));
  const picture = $derived(art[pictured.indexOf(page)] ?? null);

  const NEWS = ["app", "play", "devices", "art"];
  // One yes and one no each: what a model does is easier seen than told.
  const MODELS = [
    { model: "saves", yes: "StardewValley/Saves", no: "shader_cache" },
    { model: "process", yes: "Celeste.exe", no: "chrome.exe" },
    { model: "compress", yes: "ER0000.sl2", no: "screenshot.png" },
  ] as const;

  // It comes up by itself, over whatever was being pressed: that press went to
  // Continue, and the first page was gone before anybody saw it (27-12-2026).
  const SETTLE_MS = 600;
  let upAt = 0;
  $effect(() => {
    if (ready) upAt = performance.now();
  });
  const settling = () => !asked && performance.now() - upAt < SETTLE_MS;

  let next = $state<HTMLButtonElement>();
  function go(by: number) {
    if (settling()) return;
    at += by;
    // Back is gone on the first page: the arrows need somewhere to be.
    if (at === 0) next?.focus();
  }
  function openPrivacy() {
    onClose(told);
    openSettings("privacy");
  }
</script>

{#if ready}
  <div use:portal>
    <div class="cx cx-layer">
      <div class="cx-scrim" aria-hidden="true"></div>
      <div
        class="cx-dlg cx-welcome"
        role="dialog"
        aria-modal="true"
        aria-label="Hoard 2.0"
        use:navPopup={() => {
          if (settling()) return "stay";
          onBack(told, at);
        }}
      >
        <div class="art">
          {#key page}
            <div class="in">
              {#if page === "news"}
                <div class="wall">
                  {#each wall as url, i (WALL[i])}
                    <div class="tile">{#if url}<img src={url} alt="" />{/if}</div>
                  {/each}
                </div>
              {:else if picture}
                <img class="fill" src={picture} alt="" />
              {/if}
              <h2>{page === "thanks" ? "Hoard 2.0" : $_(`welcome20.${page}_title`)}</h2>
            </div>
          {/key}
        </div>

        <div class="band">
          <div class="text" aria-live="polite">
            {#if page === "thanks"}
              <p class="big">{$_("welcome20.thanks")}</p>
              {#if inSeason(new Date())}<p class="big ink">{$_("welcome20.season")}</p>{/if}
            {:else if page === "news"}
              <div class="cols four">
                {#each NEWS as n (n)}
                  <div><b>{$_(`welcome20.news_${n}`)}</b><span>{$_(`welcome20.news_${n}_desc`)}</span></div>
                {/each}
              </div>
            {:else if page === "models"}
              <div class="cols three">
                {#each MODELS as m (m.model)}
                  <div>
                    <b class="name">{AI_NAMES[m.model]}</b>
                    <span>{$_(`console.ai_role_${m.model}`)}</span>
                    <div class="says">
                      <span>{m.yes}</span><span>{$_(`welcome20.${m.model}_yes`)}</span>
                      <span class="no">{m.no}</span><span class="no">{$_(`welcome20.${m.model}_no`)}</span>
                    </div>
                  </div>
                {/each}
              </div>
            {:else}
              <p>{$_("welcome20.diagnostics")}</p>
              {#if watching}<p>{$_("welcome20.watching")}</p>{/if}
              <p>
                {$_($prefs?.anonymous_telemetry === false ? "welcome20.already_off" : "welcome20.turn_off", {
                  values: {
                    setting: $_("settings.telemetry_label"),
                    settings: $_("nav.settings"),
                    section: $_("settings.section_privacy"),
                  },
                })}
              </p>
            {/if}
          </div>

          <div class="foot">
            <div class="dots" aria-hidden="true">
              {#each pages as p (p)}<i class:on={p === page}></i>{/each}
            </div>
            {#if at > 0}
              <button type="button" class="cx-btn ghost" onclick={() => go(-1)}>{$_("common.back")}</button>
            {/if}
            {#if page === "diagnostics"}
              <button type="button" class="cx-btn" onclick={openPrivacy}>{$_("welcome20.open_privacy")}</button>
            {/if}
            <!-- One button all the way, so the arrows never lose their place. -->
            <button
              type="button"
              class="cx-btn"
              class:play={last}
              data-nav-start
              bind:this={next}
              onclick={() => (last ? onClose(told) : go(1))}
              >{$_(last ? (asked ? "common.close" : "tour.start") : "tour.next")}</button
            >
          </div>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .cx-welcome {
    display: flex;
    flex-direction: column;
    width: min(calc(var(--u) * 980), 100%);
    height: calc(var(--u) * 580);
    padding: 0;
    overflow: hidden;
  }
  /* The text takes what it needs, which in German is a line more, and the art the rest. */
  .art {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    background: var(--l2);
  }
  .in {
    position: absolute;
    inset: 0;
    animation: cx-welcome-in 0.3s ease-out;
  }
  .fill {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .wall {
    position: absolute;
    inset: calc(var(--u) * -70);
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    align-content: start;
    gap: calc(var(--u) * 12);
    transform: rotate(-5deg);
  }
  /* No `overflow` here: a grid item that clips may be squeezed below its own shape,
     and the rows then ran into each other. */
  .tile {
    aspect-ratio: 2 / 3;
    border-radius: calc(var(--u) * 12);
    background: var(--l1);
  }
  .tile img {
    width: 100%;
    aspect-ratio: 2 / 3;
    border-radius: inherit;
    object-fit: cover;
  }
  /* The name over the art, as on a game's page. */
  .cx-welcome h2 {
    position: absolute;
    left: calc(var(--u) * 34);
    bottom: calc(var(--u) * 14);
    margin: 0;
    font-size: calc(var(--u) * 104);
    font-weight: 900;
    letter-spacing: -0.045em;
    line-height: 1;
    white-space: nowrap;
    color: #fff;
    text-shadow: var(--halo-lg);
  }
  .cx-welcome h2:is(:lang(ja), :lang(zh)) {
    letter-spacing: 0;
  }
  .band {
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 16);
    min-height: calc(var(--u) * 232);
    padding: calc(var(--u) * 24) calc(var(--u) * 38) calc(var(--u) * 20);
    font-size: calc(var(--u) * 15);
    line-height: 1.45;
    color: var(--ink2);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 8);
    flex: 1;
  }
  .big {
    font-size: calc(var(--u) * 18);
  }
  .ink,
  .cols b {
    color: var(--ink);
    font-weight: 700;
  }
  .cols {
    display: grid;
  }
  .four {
    grid-template-columns: repeat(4, 1fr);
    gap: calc(var(--u) * 26);
  }
  .three {
    grid-template-columns: repeat(3, 1fr);
    gap: calc(var(--u) * 28);
  }
  .cols > div {
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 2);
    min-width: 0;
  }
  .cols .name {
    font-size: calc(var(--u) * 19);
  }
  .says {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: calc(var(--u) * 4) calc(var(--u) * 14);
    margin-top: auto;
    padding-top: calc(var(--u) * 10);
    font-family: var(--font-mono, monospace);
    font-size: calc(var(--u) * 12.5);
    color: var(--ink);
  }
  .says .no {
    color: var(--ink3);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: calc(var(--u) * 8);
  }
  .dots {
    display: flex;
    gap: calc(var(--u) * 7);
    margin-right: auto;
  }
  .dots i {
    width: calc(var(--u) * 8);
    height: calc(var(--u) * 8);
    border-radius: 99px;
    background: var(--fill-on);
  }
  .dots .on {
    width: calc(var(--u) * 22);
    background: var(--ink);
  }
  @keyframes cx-welcome-in {
    from {
      opacity: 0;
    }
  }
</style>
