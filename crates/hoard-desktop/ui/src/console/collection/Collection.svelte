<script lang="ts">
  /**
   * The Collection: every game in one grid on the left, in one order, whatever
   * state it is in (the state is written on each cover), and the chosen game's
   * page on the right, which scrolls as one piece from the filters at the top
   * to its last row.
   *
   * Two rules make the grid read like a console's rather than like a web page:
   * the focus moving between covers is what picks the game, and coming back to
   * the grid from anywhere else lands on the game that is picked, not on
   * whichever cover happened to be nearest.
   */
  import { onDestroy, onMount, untrack } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { _ } from "svelte-i18n";
  import * as api from "../../lib/api";
  import type { DetectionReport, PlaytimeGameInfo, PlaytimeSummary, TrackedSave } from "../../lib/api";
  import { AlertTriangle } from "@lucide/svelte";
  import { refreshArchivedSaves } from "../../lib/stores/cloud";
  import { allHours, askAllHours, RECENT } from "../allHours";
  import { keep, lastSeen, session } from "../lastSeen";
  import ServiceNotice from "../ServiceNotice.svelte";
  import { hiddenForNow } from "./session";
  import { forSave, hasAny, warningsOf } from "./warnings";
  import { activity, backupBlocked, filesUnreadable, wrongPathSuspected } from "../../lib/stores/agent";
  import { askPhoneNames, customNames, learnNames, phoneNames } from "../../lib/stores/gameNames";
  import { comparePinned, pinPosition } from "../../lib/stores/pins.svelte";
  import { offerUndo } from "../../lib/actions/navUndo";
  import { byKeys, navFocus, navMarked } from "../../lib/actions/spatialNav";
  import { prettifySlug } from "../../lib/utils/format";
  import { ChevronLeft } from "@lucide/svelte";
  import ConsolePage from "./ConsolePage.svelte";
  import { foldConsoles, newestOf } from "./consoles";
  import PickedBar from "./PickedBar.svelte";
  import Tile from "./Tile.svelte";
  import WaitingTile from "./WaitingTile.svelte";
  import { listCounts, listFilter, listOrder, listQuery } from "./view";
  import GamePage from "./GamePage.svelte";
  import { showEveryGame } from "./open";
  import { stageGame } from "../stage";
  import { switchOutMs } from "../switch";
  import { coverKey, heroUrl, warmHeroes } from "../../lib/stores/covers";
  import {
    buildGames,
    countByKind,
    keepsFilter,
    isGameRunning,
    padLibrary,
    sortGames,
    stateOf,
    type ConsoleGame,
  } from "./model";
  import { GLIDING_LOOKS, fakeLibrary, navTry } from "../../lib/stores/debug";

  const KEY = "hoard-console";
  function remembered<T>(name: string, fallback: T): T {
    try {
      const v = localStorage.getItem(`${KEY}-${name}`);
      return v === null ? fallback : (JSON.parse(v) as T);
    } catch {
      return fallback;
    }
  }
  function remember(name: string, value: unknown): void {
    try {
      localStorage.setItem(`${KEY}-${name}`, JSON.stringify(value));
    } catch {
      /* best-effort */
    }
  }

  type Seen = {
    tracked: TrackedSave[];
    report: DetectionReport | null;
    played: PlaytimeGameInfo[];
    playtime: PlaytimeSummary | null;
    ignored: string[];
    versionCounts: Record<string, number>;
  };
  // Drawn at once from the last visit; `loadAll` refreshes it behind.
  const seen = lastSeen<Seen>("collection");
  let tracked = $state<TrackedSave[]>(seen?.tracked ?? []);
  let report = $state<DetectionReport | null>(seen?.report ?? null);
  let played = $state<PlaytimeGameInfo[]>(seen?.played ?? []);
  let playtime = $state<PlaytimeSummary | null>(seen?.playtime ?? null);
  let ignored = $state<string[]>(seen?.ignored ?? []);
  let versionCounts = $state<Record<string, number>>(seen?.versionCounts ?? {});
  let loaded = $state(seen != null);

  let selected = $state<string | null>(remembered("selected", null));
  $effect(() => remember("selected", selected));

  // Relative times ("3 min ago") move on with the clock, once a minute.
  let now = $state(Date.now());
  const clock = setInterval(() => {
    if (!document.hidden) now = Date.now();
  }, 60_000);
  const onVisible = () => {
    if (!document.hidden) now = Date.now();
  };
  document.addEventListener("visibilitychange", onVisible);

  // Hidden for this session: detection still finds them, the grid leaves them out.
  const detected = $derived((report?.games ?? []).filter((d) => !$hiddenForNow.has(d.slug)));
  // Padded with doubles only when the debug panel's test library asks.
  const sources = $derived({ tracked, detected, played, playtime, allHours: $allHours, ignored, phoneNames: $phoneNames });
  const games = $derived(padLibrary(buildGames(sources), $fakeLibrary));
  const isNameless = (g: ConsoleGame) =>
    !g.catalogName && !g.doubleOf && (g.hoursOnly || g.slug.startsWith("android-"));
  const nameless = $derived(games.filter(isNameless).map((g) => g.slug).sort().join("\n"));
  $effect(() => {
    if (nameless) void askPhoneNames(nameless.split("\n"));
  });
  // A double stands for its real game: its art, name and page are that one's.
  const real = (g: ConsoleGame) => g.doubleOf ?? g;
  // The game whose wide art goes behind: a console has none of its own, so the
  // one of its games used last.
  const artOf = (g: ConsoleGame) => newestOf(real(g));
  const warnings = $derived(warningsOf(report));
  const trackedPaths = $derived(tracked.filter((t) => !t.orphan && t.local_path).map((t) => t.local_path));
  // Games whose folders have something to say. The page of the game says what;
  // the grid only points at the first one, as the Panel's tray of cards did.
  // The service's own sticky ones count too (`SaveWarnings.svelte`).
  const stuck = (id: string) => !!($wrongPathSuspected[id] || $backupBlocked[id] || $filesUnreadable[id]);
  const warned = $derived(
    games.filter(
      (g) =>
        !g.doubleOf &&
        g.kind === "tracked" &&
        g.saves.some((s) => hasAny(forSave(warnings, s.save_id)) || stuck(s.save_id)),
    ),
  );
  const nameOf = (g: ConsoleGame) => {
    const r = real(g);
    return $customNames[r.slug] ?? r.catalogName ?? prettifySlug(r.slug);
  };
  // Which of the games Steam Cloud keeps, for the "No store cloud" filter: one
  // question to the service for the whole list, again only when the list of
  // games changes, not on each reload of the same games.
  let storeCloud = $state<Set<string> | null>(null);
  const slugList = $derived([...new Set(games.map((g) => g.slug))].sort().join("\n"));
  $effect(() => {
    const slugs = slugList ? slugList.split("\n") : [];
    let alive = true;
    api
      .steamCloudGames(slugs)
      .then((found) => alive && (storeCloud = new Set(found)))
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  const counts = $derived(countByKind(games, storeCloud));
  $effect(() => listCounts.set(counts));
  const fold = (s: string) =>
    s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase();
  $effect(() => learnNames(Object.fromEntries(games.flatMap((g) => (g.catalogName ? [[g.slug, g.catalogName]] : [])))));
  const query = $derived(fold($listQuery.trim()));
  const matchesQuery = (g: ConsoleGame) =>
    !query ||
    fold(nameOf(g)).includes(query) ||
    (g.catalogName != null && fold(g.catalogName).includes(query)) ||
    // A phone game's is its package: "com" brought them all.
    (!g.slug.startsWith("android-") && g.slug.includes(query));
  const inOrder = (list: ConsoleGame[]) =>
    sortGames(list, $listOrder, nameOf, comparePinned, (g) => isGameRunning(g, $activity));
  // Every game there is to show, and the grid: the games of a console in one
  // tile (`consoles.ts`). Looking for a game by name brings the game itself.
  const found = $derived(inOrder(games.filter((g) => keepsFilter(g, $listFilter, storeCloud) && matchesQuery(g))));
  const shown = $derived(query ? found : inOrder(foldConsoles(found, (g) => pinPosition(g.slug) > 0)));
  // The tile that is picked, and the game whose page is open: one of a console's
  // games is chosen by its own slug, and its console's tile stays lit.
  const current = $derived(
    shown.find((g) => g.slug === selected || g.console?.games.some((o) => o.slug === selected)) ?? shown[0] ?? null,
  );
  const open = $derived(current?.console?.games.find((g) => g.slug === selected) ?? current);

  // ---- data

  // Reloads overlap (after a change, when activity lands, after a scan) and
  // the service answers them in any order. Only the newest answer of each
  // kind is drawn: an older one arriving last painted the game as it was
  // before the change, a paused switch going off and on again (Dec 2026).
  //
  // And each kind is drawn the moment it lands, not once all of them have:
  // the version counts ask the server, and on a network that dropped packets
  // the whole page waited for them, black, before showing games that were on
  // disk all along (Windows, 07-12-2026).
  let loadsAsked = 0;
  const drawnAt: Record<string, number> = {};
  function draw<T>(n: number, kind: string, ask: Promise<T>, put: (v: T) => void): Promise<void> {
    return ask.then(
      (v) => {
        if (n < (drawnAt[kind] ?? 0)) return;
        drawnAt[kind] = n;
        put(v);
        keepNow();
      },
      () => {},
    );
  }
  function keepNow(): void {
    keep<Seen>("collection", $state.snapshot({ tracked, report, played, playtime, ignored, versionCounts }));
  }

  async function loadAll(): Promise<void> {
    const n = ++loadsAsked;
    // The first time, this machine's games straight from disk: no network on
    // that road, so the grid fills at once. The full list replaces it.
    if (!loaded) {
      void api.listLocalSaves().then(
        (saves) => {
          if (drawnAt.tracked !== undefined) return;
          tracked = saves;
          loaded = true;
        },
        () => {},
      );
    }
    // Not waited for: this device's hours stand until the server answers.
    void askAllHours(RECENT);
    await Promise.all([
      draw(n, "tracked", api.listLibrary(), (l) => {
        tracked = l.saves;
        serverWord = l.server;
        loaded = true;
      }),
      draw(n, "report", api.cachedDetection(), (d) => {
        if (d) report = d;
        // Nothing scanned yet this session: what the Library did on opening.
        else void api.scanLibrary().then((r) => (report = r)).catch(() => {});
      }),
      draw(n, "played", api.listPlaytimeGames(), (v) => (played = v)),
      // Together: hours drawn before the ignored list would show its games.
      draw(n, "playtime", Promise.all([api.listPlaytime(), api.listIgnoredSlugs()]), ([hours, slugs]) => {
        playtime = hours;
        ignored = slugs;
      }),
      draw(n, "counts", api.listVersionCounts(), (v) => {
        if (v) versionCounts = v;
      }),
    ]);
    loaded = true;
  }

  // ---- waiting for the server

  // Whether the server's word is in the list: `null` until the first full
  // list says. A page drawn from the last visit had it, so it starts at yes.
  let serverWord = $state<boolean | null>(seen ? true : null);
  // The first answer is late. On a good network it lands in a blink, and a
  // stand-in that flashed for that blink would be noise.
  let late = $state(false);
  const waitingServer = $derived(serverWord === false || (serverWord === null && late));

  // What the cloud-only games looked like last time, for the stand-in. Tied
  // to the account, so another one never sees these covers.
  type Remembered = { session: string; covers: { slug: string; appId: number | null }[] };
  const lastCloud = remembered<Remembered | null>("cloud-covers", null);
  let cloudCovers = $state(lastCloud && lastCloud.session === session() ? lastCloud.covers : []);
  $effect(() => {
    if (serverWord !== true || !loaded) return;
    const covers = games
      .filter((g) => g.kind === "cloud")
      .slice(0, 4)
      .map((g) => ({ slug: g.slug, appId: g.steamAppId }));
    cloudCovers = covers;
    remember("cloud-covers", { session: session(), covers } satisfies Remembered);
  });

  // Asks again on its own while the server is quiet. The service stops asking
  // for 30 s after an unanswered listing (`SERVER_QUIET`), so sooner than that
  // would only get the same answer back. A network that comes back says so.
  $effect(() => {
    if (serverWord !== false) return;
    const again = () => void loadAll();
    const t = setInterval(again, 35_000);
    window.addEventListener("online", again);
    return () => {
      clearInterval(t);
      window.removeEventListener("online", again);
    };
  });

  // A backup that lands changes versions and sizes, and so does a version
  // brought down from the cloud: read them again, once, after the burst (a
  // game saving three folders at once is one reload).
  let reloadTimer: ReturnType<typeof setTimeout> | undefined;
  function reloadSoon(): void {
    clearTimeout(reloadTimer);
    reloadTimer = setTimeout(() => void loadAll(), 1200);
  }
  const lastState = new Map<string, string>();
  const lastVersion = new Map<string, number | undefined>();
  const wasRunning = new Set<string>();
  const unsubActivity = activity.subscribe((map) => {
    let landed = false;
    for (const [id, a] of Object.entries(map)) {
      if (lastState.get(id) !== a.state && (a.state === "ok" || a.state === "partial")) landed = true;
      lastState.set(id, a.state);
      // A restore leaves `state` alone: only the version says it landed. The
      // page said v7828 with v7831 on disk (26-12-2026).
      if (lastVersion.get(id) !== a.last_version) landed = true;
      lastVersion.set(id, a.last_version);
      const running = a.running_since != null;
      if (wasRunning.has(id) && !running) {
        wasRunning.delete(id);
        landed = true;
      } else if (running) {
        wasRunning.add(id);
      }
    }
    if (landed && loaded) reloadSoon();
  });

  let unlisten: UnlistenFn | null = null;
  let slow: ReturnType<typeof setTimeout> | undefined;
  onMount(() => {
    void loadAll();
    slow = setTimeout(() => (late = true), 1500);
    // Saves frozen after a plan change, which their page offers to reactivate.
    void refreshArchivedSaves();
    // Automatic mode tracks what it finds on its own: the grid has to hear it.
    listen("automatic-scan-complete", () => reloadSoon())
      .then((u) => (unlisten = u))
      .catch(() => {});
  });
  onDestroy(() => {
    clearInterval(clock);
    document.removeEventListener("visibilitychange", onVisible);
    clearTimeout(slow);
    clearTimeout(reloadTimer);
    clearTimeout(stillTimer);
    unsubActivity();
    unlisten?.();
  });

  // ---- a new game on the page
  // What the page draws: the chosen game, once the last one has faded out
  // (`switch.ts`). Held down the grid it stays out until the choice rests,
  // instead of flashing every game it passes. The same game with fresh
  // numbers (a reload) is drawn at once.
  let onPage = $state<ConsoleGame | null>(null);
  let switching = $state(false);
  $effect(() => {
    const g = open;
    const was = untrack(() => onPage);
    if (!g || !was || g.slug === was.slug) {
      onPage = g;
      switching = false;
      return;
    }
    switching = true;
    const wait = setTimeout(() => {
      onPage = untrack(() => open);
      switching = false;
    }, switchOutMs());
    return () => clearTimeout(wait);
  });

  // ---- the art behind the app
  // `Stage.svelte` paints it, behind everything; this says which game. Not
  // cleared when the Collection closes: Settings keeps the last one.
  const heroKey = $derived(open ? coverKey(artOf(open).steamAppId, artOf(open).slug) : null);
  $effect(() => {
    const key = heroKey;
    const openNow = untrack(() => open);
    const g = openNow && artOf(openNow);
    if (!key || !g) {
      // Before the list is in there is no game yet, which is not "none": the
      // art of the last one stays rather than going black for a moment.
      if (loaded) stageGame.set(null);
      return;
    }
    stageGame.set({ key, appId: g.steamAppId, slug: g.slug });
    // The neighbours once the chosen one is in: `heroUrl` shares the request
    // the stage made.
    const wait = setTimeout(() => {
      void heroUrl(key, g.steamAppId).then(() => fetchAround(key));
    }, 80);
    return () => clearTimeout(wait);
  });

  // The games one press away, fetched while nobody is waiting on them: next and
  // previous, then the ones above and below in a three-wide grid.
  let aroundRun = 0;
  async function fetchAround(key: string) {
    const run = ++aroundRun;
    const at = shown.findIndex((g) => coverKey(artOf(g).steamAppId, artOf(g).slug) === key);
    if (at < 0) return;
    for (const d of [1, -1, 3, -3, 2, -2]) {
      const g = shown[at + d] && artOf(shown[at + d]);
      const k = g && coverKey(g.steamAppId, g.slug);
      if (!k) continue;
      await heroUrl(k, g.steamAppId);
      if (run !== aroundRun) return;
    }
  }

  // The rest made on disk in the background (`hero_warm`), a game at a time:
  // the first few dozen in the order on screen, the ones reached soonest. A
  // whole library's art is hundreds of megabytes nobody asked for.
  const WARM_MAX = 60;
  let warmed = "";
  $effect(() => {
    const games = shown
      .slice(0, WARM_MAX)
      .map((g) => ({ key: coverKey(artOf(g).steamAppId, artOf(g).slug), appId: artOf(g).steamAppId }))
      .filter((g, i, all): g is { key: string; appId: number | null } => !!g.key && all.findIndex((o) => o.key === g.key) === i);
    const sig = games.map((g) => g.key).join("|");
    if (!games.length || sig === warmed) return;
    const wait = setTimeout(() => {
      warmed = sig;
      warmHeroes(games);
    }, 2500);
    return () => clearTimeout(wait);
  });

  // ---- focus

  let grid = $state<HTMLElement | null>(null);
  let page = $state<HTMLElement | null>(null);

  // The wheel slides the covers under a pointer that stays put, and each one
  // it crosses grows and puts up its pencil. In the app, on a GPU, that churn
  // made the grid's scrollbar flicker (11-12-2026); between two columns, where
  // the pointer crosses no cover, it did not. So the tiles take no pointer
  // until the grid has been still for a moment.
  const STILL_MS = 150;
  let scrolling = $state(false);
  let stillTimer: ReturnType<typeof setTimeout> | undefined;

  function onGridScroll() {
    scrolling = true;
    clearTimeout(stillTimer);
    stillTimer = setTimeout(() => (scrolling = false), STILL_MS);
  }

  // The cover the eye is on (`data-hot`): the one under the pointer while the
  // hand is on the mouse, the one the arrows marked otherwise, never both. It
  // alone grows, the others dim (`lit`), and the frame of a gliding look goes
  // to it (`stores/debug.ts`, `navTry`). Under the pointer it is only looked
  // at: the game's page changes with a click, as before. The mouse had none of
  // it until 13-12-2026 («que el ratón también tenga animaciones»).
  let hovered = $state<HTMLElement | null>(null);
  // A finger leaves the last cover it touched hovered: the box is for a mouse.
  let mouse = $state(false);
  function onGridPointerMove(e: PointerEvent) {
    mouse = e.pointerType === "mouse";
    // With the covers out of the pointer's reach (`nav-still`, `scrolling`)
    // the grid itself is the target, and nothing is under the pointer.
    const tile = e.target instanceof Element ? e.target.closest<HTMLElement>("[data-tile]") : null;
    // Between two covers the last one stays lit until the next: with the
    // game whose page is open lit in the gaps (below), each crossing bobbed
    // it up and down.
    if (tile && tile !== hovered) hovered = tile;
  }
  // The arrows or a controller moved: the eye follows them, not the pointer.
  $effect(() => {
    if ($navMarked) untrack(() => (hovered = null));
  });
  const markedTile = $derived(
    $navMarked && grid?.contains($navMarked) && $navMarked.matches("[data-tile]") ? $navMarked : null,
  );
  // The game whose page is open stays lit while nothing else is looked at,
  // a little less grown (`resting`, `console.css`), the others as dim: you
  // are inside that game (14-12-2026, «que se quede este oscurecimiento y
  // este diseño mientras estoy dentro del juego»). Looking at another takes
  // the light off it until the pointer leaves the grid.
  let homeTile = $state<HTMLElement | null>(null);
  $effect(() => {
    void shown;
    homeTile = tileOf(current?.slug);
  });
  // Only while some of it is in sight: scrolled away, it left every cover
  // on screen dimmed round none.
  let homeSeen = $state(true);
  $effect(() => {
    const el = homeTile;
    const root = grid;
    if (!el || !root) return;
    const watch = new IntersectionObserver(([seen]) => (homeSeen = seen.isIntersecting), { root });
    watch.observe(el);
    return () => watch.disconnect();
  });
  const looked = $derived(hovered?.isConnected ? hovered : markedTile);
  const hot = $derived(looked ?? (homeTile?.isConnected && homeSeen ? homeTile : null));
  const resting = $derived(!looked && hot != null);
  let hotEl: HTMLElement | null = null;
  $effect(() => {
    const el = hot;
    if (hotEl && hotEl !== el) hotEl.removeAttribute("data-hot");
    el?.setAttribute("data-hot", "");
    hotEl = el;
  });
  // The frame is laid out from the tile's own box, not its grown one: it is
  // mid-growth the moment it is marked. Laid out again when the covers move
  // under it: the window resized, the list filtered or sorted.
  let glideAt = $state({ x: 0, y: 0, w: 0, h: 0 });
  let relayout = $state(0);
  const lit = $derived(!!hot);
  const gliding = $derived(GLIDING_LOOKS.includes($navTry.look));
  const glideOn = $derived(gliding && lit);
  $effect(() => {
    const el = hot;
    void relayout;
    void shown;
    if (gliding && el) glideAt = { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight };
  });

  function tileOf(slug: string | undefined): HTMLElement | null {
    if (!grid || !slug) return null;
    return grid.querySelector<HTMLElement>(`[data-tile][data-slug="${CSS.escape(slug)}"]`);
  }

  function onGridFocusIn(e: FocusEvent) {
    const tile = (e.target as HTMLElement).closest<HTMLElement>("[data-tile]");
    if (!tile || !byKeys()) return;
    const from = e.relatedTarget as Node | null;
    if (!from || !grid?.contains(from)) {
      const home = tileOf(current?.slug);
      if (home && home !== tile) {
        navFocus(home);
        return;
      }
    }
    selected = tile.dataset.slug ?? selected;
  }

  function showWarned() {
    showEveryGame();
    selected = warned[0].slug;
  }

  // ---- several at once
  // Picked with the box on the cover (`Tile.svelte`). While any is, a click on
  // a cover adds it or takes it out instead of opening its game.
  let pickedSlugs = $state<string[]>([]);
  const removable = (g: ConsoleGame) => !g.doubleOf;
  const picked = $derived(games.filter((g) => pickedSlugs.includes(g.slug) && removable(g)));

  // A console's box is its games', all of them.
  const slugsOf = (g: ConsoleGame) => g.console?.games.map((o) => o.slug) ?? [g.slug];
  const isPicked = (g: ConsoleGame) => slugsOf(g).every((s) => pickedSlugs.includes(s));

  function toggle(g: ConsoleGame) {
    const slugs = slugsOf(g);
    const rest = pickedSlugs.filter((s) => !slugs.includes(s));
    pickedSlugs = isPicked(g) ? rest : [...rest, ...slugs];
  }

  /** B with several picked lets go of them all, which took a while to pick. */
  function unpick() {
    const were = pickedSlugs;
    pickedSlugs = [];
    offerUndo(() => (pickedSlugs = were));
  }

  function pick(g: ConsoleGame) {
    if (picked.length > 0 && removable(g)) {
      toggle(g);
      return;
    }
    selected = g.slug;
    if (byKeys()) void intoPage();
  }

  /** A on a cover goes into its page, onto the first thing it offers. Right
   *  after an arrow the page is still the last game's, fading out and inert,
   *  and the press was lost: it waits for this one's, unless the user has
   *  moved on by then. */
  async function intoPage() {
    const from = document.activeElement;
    do await new Promise((r) => setTimeout(r, switching ? 20 : 0));
    while (switching && document.activeElement === from);
    if (document.activeElement !== from) return;
    const first = page?.querySelector<HTMLElement>(".cx-acts button:not([disabled]):not([aria-disabled])");
    if (first) navFocus(first);
  }

  // ---- in and out of a console's games
  function openInConsole(slug: string) {
    selected = slug;
    if (page) page.scrollTop = 0;
    if (byKeys()) focusOnPage(".cx-back");
  }

  function toConsole() {
    const from = selected;
    selected = current?.slug ?? selected;
    if (byKeys() && from) focusOnPage(`.game[data-slug="${CSS.escape(from)}"]`);
  }

  /** Once the page that has it is drawn: the last one fades out first. */
  function focusOnPage(selector: string) {
    setTimeout(() => {
      const el = page?.querySelector<HTMLElement>(selector);
      if (el) navFocus(el);
    }, switchOutMs() + 60);
  }

  // B on the page goes back to the game's cover, or to its console's page. On
  // the element itself rather than as an attribute: the page is a region, not a
  // control.
  $effect(() => {
    const el = page;
    if (!el) return;
    el.addEventListener("keydown", onPageKey);
    return () => el.removeEventListener("keydown", onPageKey);
  });

  function onPageKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    if ((e.target as HTMLElement).closest('[role="dialog"], [data-nav-popup]')) return;
    if (current?.console && open !== current) {
      e.preventDefault();
      const from = selected;
      toConsole();
      if (from) offerUndo(() => openInConsole(from));
      return;
    }
    const home = tileOf(current?.slug);
    if (!home) return;
    e.preventDefault();
    navFocus(home);
  }
</script>

<svelte:window onresize={() => relayout++} />

<div class="cx-col">
  <div
    class="cx-grid scroll"
    class:scrolling
    class:lit
    class:resting
    class:mouse
    data-tour="cx-grid"
    bind:this={grid}
    onscroll={onGridScroll}
    onpointermove={onGridPointerMove}
    onpointerleave={() => (hovered = null)}
    data-nav-region
    data-nav-even
    role="listbox"
    aria-label={$_("console.collection")}
    tabindex="-1"
    onfocusin={onGridFocusIn}
  >
    <!-- First, where it is seen: at the end of a long list nobody would. Its
         games are the ones missing, not the last ones. -->
    {#if gliding}
      <div
        class="cx-glide"
        class:on={glideOn}
        style="width: {glideAt.w}px; height: {glideAt.h}px; transform: translate({glideAt.x}px, {glideAt.y}px) scale(var(--hot-s, 1.04))"
        aria-hidden="true"
      ></div>
    {/if}
    {#if waitingServer && ($listFilter === "all" || $listFilter === "cloud")}
      <WaitingTile covers={cloudCovers} />
    {/if}
    {#each shown as g (g.slug)}
      <Tile
        game={g}
        name={nameOf(g)}
        status={stateOf(g, $activity)}
        selected={g.slug === current?.slug}
        pinned={pinPosition(g.slug) > 0}
        picked={isPicked(g)}
        {now}
        onpick={() => pick(g)}
        onbox={removable(g) ? () => toggle(g) : undefined}
      />
    {:else}
      {#if loaded && !waitingServer}
        <p class="cx-empty" style="grid-column: 1 / -1">{$_(query ? "console.find_none" : "console.empty")}</p>
      {/if}
    {/each}
  </div>

  <div
    class="cx-page scroll"
    bind:this={page}
    data-nav-region
    role="region"
    data-back="console.hint_list"
    data-tour="cx-page"
  >
    <div class="cx-pagein">
      {#if picked.length > 0}
        <PickedBar
          games={picked}
          {nameOf}
          {versionCounts}
          onAll={() => (pickedSlugs = [...new Set([...pickedSlugs, ...shown.filter(removable).flatMap(slugsOf)])])}
          onClear={() => (pickedSlugs = [])}
          onBack={unpick}
          onRemoved={(gone) => {
            pickedSlugs = pickedSlugs.filter((s) => !gone.includes(s));
            void loadAll();
          }}
        />
      {/if}
      <ServiceNotice />
      {#if warned.length > 0 && !warned.some((g) => g.slug === open?.slug)}
        <div class="cx-row warn cx-notice">
          <div>
            <div class="rt"><AlertTriangle size="1em" />{$_("warnings.summary", { values: { count: warned.length } })}</div>
          </div>
          <div class="rc">
            <button type="button" class="cx-btn muted" onclick={showWarned}
              >{$_("warnings.expand")}</button
            >
          </div>
        </div>
      {/if}
      {#if onPage}
        <!-- Inert while it fades: what it shows is the game being left. -->
        <div class="cx-switch" class:out={switching} inert={switching}>
          {#if onPage.console}
            <ConsolePage
              tile={onPage}
              status={stateOf(onPage, $activity)}
              statusOf={(g) => stateOf(g, $activity)}
              {nameOf}
              {versionCounts}
              {now}
              onOpen={openInConsole}
              onChanged={() => loadAll()}
            />
          {:else}
            {#if current?.console && current !== onPage}
              <button type="button" class="cx-btn muted cx-back" onclick={toConsole}
                ><ChevronLeft size="1.05em" />{nameOf(current)}</button
              >
            {/if}
            <GamePage
              game={real(onPage)}
              name={nameOf(onPage)}
              status={stateOf(real(onPage), $activity)}
              {versionCounts}
              {playtime}
              {now}
              {warnings}
              {trackedPaths}
              onChanged={() => loadAll()}
            />
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>
