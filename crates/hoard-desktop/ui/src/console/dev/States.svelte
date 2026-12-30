<script lang="ts">
  /**
   * Every state a game can show, side by side: on its cover and at the head
   * of its page. Development only (`#/states`, see `Console.svelte`): the real
   * `Tile` and `StateMark`, each forced into one state, so a change to how a
   * state looks is seen in all of them at once instead of waiting for a game
   * to fail, pause or upload.
   */
  import Tile from "../collection/Tile.svelte";
  import StateMark from "../collection/StateMark.svelte";
  import WaitingTile from "../collection/WaitingTile.svelte";
  import type { ConsoleGame, GameState, Kind } from "../collection/model";

  const now = Date.now();
  const ago = (min: number) => new Date(now - min * 60_000).toISOString();

  type Case = {
    slug: string;
    name: string;
    kind: Kind;
    status: GameState;
    when: string;
    pinned?: boolean;
    selected?: boolean;
  };

  const GROUPS: { title: string; cases: Case[] }[] = [
    {
      title: "Backed up: the time since the last copy",
      cases: [
        { slug: "hades", name: "Hades", kind: "tracked", status: { kind: "ok", at: ago(0.2) }, when: "Under a minute ago." },
        { slug: "stardew-valley", name: "Stardew Valley", kind: "tracked", status: { kind: "ok", at: ago(20) }, when: "Minutes, under an hour." },
        { slug: "satisfactory", name: "Satisfactory", kind: "tracked", status: { kind: "ok", at: ago(300) }, when: "Hours, under a day." },
        { slug: "celeste", name: "Celeste", kind: "tracked", status: { kind: "ok", at: ago(1500) }, when: "Yesterday is 1 day." },
        { slug: "factorio", name: "Factorio", kind: "tracked", status: { kind: "ok", at: ago(18 * 1440) }, when: "Days, with no upper limit." },
      ],
    },
    {
      title: "Working",
      cases: [
        { slug: "elden-ring", name: "Elden Ring", kind: "tracked", status: { kind: "running" }, when: "The game is open right now." },
        { slug: "cyberpunk-2077", name: "Cyberpunk 2077", kind: "tracked", status: { kind: "uploading" }, when: "A copy is on its way up right now." },
      ],
    },
    {
      title: "Needs a look",
      cases: [
        { slug: "minecraft-java-edition", name: "Minecraft", kind: "tracked", status: { kind: "failed", retrying: true }, when: "The last copy failed and Hoard will try again on its own." },
        { slug: "stellaris", name: "Stellaris", kind: "tracked", status: { kind: "failed", retrying: false }, when: "The last copy failed and Hoard stopped retrying it." },
        { slug: "hollow-knight", name: "Hollow Knight", kind: "tracked", status: { kind: "paused" }, when: "Every folder of the game is paused by the user." },
        { slug: "dead-cells", name: "Dead Cells", kind: "tracked", status: { kind: "none" }, when: "Tracked, and no copy made yet." },
      ],
    },
    {
      title: "Not backed up from this machine",
      cases: [
        { slug: "anno-1800", name: "Anno 1800", kind: "cloud", status: { kind: "cloud" }, when: "Its folders are in the cloud from another machine; none here." },
        { slug: "hades", name: "Hades", kind: "tracked", status: { kind: "steam" }, when: "Left to Steam Cloud, by the default or by its own choice." },
        { slug: "victoria-3", name: "Victoria 3", kind: "detected", status: { kind: "detected" }, when: "Detection found its saves on this machine; not tracked yet." },
        { slug: "europa-universalis-v", name: "Europa Universalis V", kind: "played", status: { kind: "played", seconds: 52 * 3600 }, when: "Hoard saw it played but knows no save folder for it." },
        { slug: "sid-meier-s-civilization-vii", name: "Civilization VII", kind: "played", status: { kind: "excluded" }, when: "Played, and left out of the hours by the user." },
      ],
    },
    {
      title: "On top of any state",
      cases: [
        { slug: "hades", name: "Hades", kind: "tracked", status: { kind: "ok", at: ago(60) }, when: "Pinned: first in the list.", pinned: true },
        { slug: "celeste", name: "Celeste", kind: "tracked", status: { kind: "ok", at: ago(60) }, when: "The game whose page is open.", selected: true },
        { slug: "a-game-with-no-art", name: "No Art Yet", kind: "tracked", status: { kind: "ok", at: ago(60) }, when: "No cover anywhere: the test card." },
      ],
    },
  ];

  function game(c: Case): ConsoleGame {
    return {
      slug: c.slug,
      kind: c.kind,
      catalogName: c.name,
      saves: [],
      cloudOnly: [],
      detected: null,
      played: null,
      steamAppId: null,
      seconds: 0,
      secondsHere: 0,
      lastPlayed: null,
      lastPlayedMs: null,
      lastBackup: null,
    };
  }

  const LAST_CLOUD = [
    { slug: "anno-1800", appId: null },
    { slug: "victoria-3", appId: null },
    { slug: "europa-universalis-v", appId: null },
    { slug: "sid-meier-s-civilization-vii", appId: null },
  ];
</script>

<div class="states scroll">
  {#each GROUPS as g (g.title)}
    <h2>{g.title}</h2>
    <div class="row">
      {#each g.cases as c, i (i)}
        <div class="case">
          <div class="tile">
            <Tile
              game={game(c)}
              name={c.name}
              status={c.status}
              selected={!!c.selected}
              pinned={!!c.pinned}
              {now}
              onpick={() => {}}
            />
          </div>
          <div class="cx-meta"><StateMark status={c.status} {now} /></div>
          <p>{c.when}</p>
        </div>
      {/each}
    </div>
  {/each}
  <h2>While the server does not answer</h2>
  <div class="row">
    <div class="case">
      <div class="tile"><WaitingTile covers={LAST_CLOUD} /></div>
      <p>First in the grid: the cloud's games from last time, until the list has the server's word.</p>
    </div>
    <div class="case">
      <div class="tile"><WaitingTile covers={[]} /></div>
      <p>The same with nothing remembered: a first start, or another account.</p>
    </div>
  </div>
</div>

<style>
  .states {
    min-height: 0;
    overflow-y: auto;
    padding: calc(var(--u) * 8) calc(var(--u) * 40) calc(var(--u) * 60);
  }
  h2 {
    color: var(--ink2);
    font-size: calc(var(--u) * 14);
    font-weight: 900;
    margin: calc(var(--u) * 22) 0 calc(var(--u) * 12);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--u) * 22);
  }
  .case {
    width: calc(var(--u) * 150);
    display: flex;
    flex-direction: column;
    gap: calc(var(--u) * 8);
  }
  .tile {
    display: grid;
  }
  .case p {
    color: var(--ink3);
    font-size: calc(var(--u) * 12);
    line-height: 1.35;
    margin: 0;
  }
</style>
