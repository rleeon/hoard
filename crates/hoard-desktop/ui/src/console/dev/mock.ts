/**
 * The app in a plain browser, with made-up data: `pnpm dev`, then open
 * `http://localhost:1420/?mock`. Only in development and only with `?mock`;
 * inside the real window `__TAURI_INTERNALS__` exists and none of this runs.
 *
 * Covers are not in the repo and never will be. Point `HOARD_MOCK_COVERS` at a
 * folder of `<slug>.jpg` served over HTTP and Vite proxies it under
 * `/mock-covers` (`vite.config.ts`); without it every game shows its initial.
 *
 * More switches in the query: `&frame` draws the window's own frame, as on
 * Windows, `&cpu` says no GPU paints the page, `&tour` plays the welcome tour,
 * and `&oldserver` answers like a server that can't pin, secure or name
 * versions, or cap a game's, and `&selfhosted` is one of the user's own, with a
 * trash. `&consoles` adds a front end's saves, a tile per console. The folder
 * picker always answers an emulator's shared folder, or `&pick=<path>`.
 */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type * as api from "../../lib/api";
import { STAGE_DEFAULTS, type StagePicture } from "../../lib/stores/debug";
import { withMarks } from "../history/marks";
import { mockArtScreenshots, mockArtSearch, mockArtSize } from "./mockArt";

const wanted =
  import.meta.env.DEV &&
  typeof window !== "undefined" &&
  !("__TAURI_INTERNALS__" in window) &&
  new URLSearchParams(window.location.search).has("mock");

// Everything lives inside `install`: the build replaces `import.meta.env.DEV`
// with `false`, drops the call, and with it every line below.
if (wanted) install();

function install(): void {
  const query = new URLSearchParams(window.location.search);
  const H = 3600;
  const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
  const day = (n: number) => {
    const d = new Date(Date.now() - n * 86_400_000);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };

  type Seed = [slug: string, minutesAgo: number | null, versions: number, mb: number, hours: number, extra?: { paused?: boolean; slots?: number }];
  const TRACKED: Seed[] = [
    ["elden-ring", 3, 42, 38, 212],
    ["hades", 60, 31, 2, 96],
    ["stardew-valley", 8, 57, 5, 133],
    ["satisfactory", 20, 20, 62, 204],
    ["cyberpunk-2077", 300, 39, 212, 147, { slots: 2 }],
    ["celeste", 1440, 18, 0.2, 41],
    ["factorio", 2880, 24, 96, 318],
    ["minecraft-java-edition", 4320, 15, 143, 77],
    ["stellaris", 8640, 22, 18, 164],
    ["hollow-knight", 12960, 12, 1, 58, { paused: true }],
    ["dead-cells", null, 0, 1, 12],
    ["cell-to-singularity-evolution-never-ends", 28800, 2, 0.3, 6],
    // No art anywhere: the test card on its cover and behind its page.
    ["need-for-speed-underground-2", 90, 6, 3, 27],
    // Light art right behind the title and the buttons: what is drawn over
    // the picture has to read on these too (Dec 2026).
    ["plan-b-terraform", 4320, 1, 30.4, 0],
    ["sid-meier-s-civilization-vii", 30240, 26, 210, 71],
  ];
  const STEAM_CLOUD = ["elden-ring", "stardew-valley", "hades", "celeste", "cyberpunk-2077", "satisfactory", "fallout-4"];
  const CLOUD: Seed[] = [
    ["anno-1800", 20160, 33, 640, 88],
    ["victoria-3", 43200, 14, 120, 52],
    ["europa-universalis-v", 5760, 9, 95, 31],
  ];
  const DETECTED = [
    ["fallout-4", "Fallout 4", 377160],
    ["s-t-a-l-k-e-r-2-heart-of-chornobyl", "S.T.A.L.K.E.R. 2: Heart of Chornobyl", 1643320],
    ["warhammer-40-000-space-marine-ii", "Warhammer 40,000: Space Marine 2", 2183900],
    ["lethal-company", "Lethal Company", 1966720],
    ["kerbal-space-program", "Kerbal Space Program", 220200],
    ["fallout-new-vegas", "Fallout: New Vegas", 22380],
  ] as const;
  const PLAYED = [
    ["r-e-p-o", "R.E.P.O.", 19],
    ["peak", "PEAK", 8],
  ] as const;

  const logLines = Array.from({ length: 420 }, (_, i) => {
    const lv = i % 37 === 0 ? "ERROR" : i % 11 === 0 ? "WARN" : i % 3 === 0 ? "DEBUG" : "INFO";
    const msg = [
      "backup complete save=factorio-1 version=24 files=98 bytes=10.5MB",
      "watcher armed path=~/.local/share/factorio/saves",
      "poll: 0 changes",
      "upload chunk 3/7 took 412ms",
      "refusing to back up: folder looks like a different game (RUNE)",
    ][i % 5];
    return {
      timestamp: new Date(Date.now() - (420 - i) * 47_000).toISOString(),
      level: lv,
      message: msg,
      source: i % 4 === 0 ? "app" : "service",
    };
  });

  const mirrors: Record<string, { path: string; status: string; sides?: unknown }[]> = {
    "factorio-1": [
      {
        path: "~/.var/app/com.factorio/saves",
        status: "conflict",
        sides: { primary_files: 98, mirror_files: 97, primary_newest: ago(3), mirror_newest: ago(60 * 26) },
      },
    ],
  };

  let excluded = ["D:\\Copias de seguridad", "E:\\Emuladores viejos"];

  const SHARED = "D:\\RetroBat\\saves\\snes";
  const loose = (stem: string, files: number, states: number, bytes: number) => ({
    name: stem.replace(/ \(.*$/, ""),
    stem,
    path: `${SHARED}\\${stem}.*`,
    slug: `emu-snes-${stem.replace(/ \(.*$/, "").toLowerCase().replace(/[^a-z0-9]+/g, "-")}`,
    files,
    states,
    bytes,
  });
  let sharedGames = [
    loose("Chrono Trigger (USA)", 3, 2, 412_000),
    loose("EarthBound (USA)", 1, 0, 8_192),
    loose("Super Metroid (Japan, USA)", 6, 5, 1_140_000),
    loose("Zelda - A Link to the Past (Europe)", 0, 0, 0),
  ];

  const typeFiles: Record<string, [string, number][]> = {
    sl2: [["ER0000.sl2", 28_400_000]],
    ini: [
      ["replays/partida-larga.ini", 3_300],
      ["GraphicsConfig.ini", 800],
    ],
    bak: [["ER0000.sl2.bak", 28_400_000]],
  };

  // save id, copies, MB, minutes since the newest
  let conflicts: [string, number, number, number][] = [
    ["factorio-1", 498, 11240, 2],
    ["stardew-valley-1", 3, 4, 60 * 30],
    ["gone-save", 1, 12, 60 * 24 * 5],
  ];

  function save(seed: Seed, orphan: boolean, slot = 1) {
    const [slug, min, versions, mb, , extra] = seed;
    return {
      save_id: `${slug}-${slot}`,
      game_slug: slug,
      label: slot === 1 ? "main" : `slot-${slot}`,
      name: slot === 2 ? "Mods" : null,
      slot,
      local_path: orphan ? "" : `~/.local/share/${slug}/saves${slot > 1 ? `-${slot}` : ""}`,
      cloud_version_num: versions || null,
      local_version_num: orphan ? null : versions || null,
      last_backup_at: min === null ? null : ago(min),
      paused: extra?.paused ?? false,
      left_to_steam: false,
      total_size_bytes: Math.round(mb * 1024 * 1024 * 9),
      orphan,
      local_size_bytes: orphan ? null : Math.round(mb * 1024 * 1024),
      preset: null,
      allow_device_local: null,
    };
  }

  const tracked = [
    ...TRACKED.flatMap((s) => Array.from({ length: s[5]?.slots ?? 1 }, (_, i) => save(s, false, i + 1))),
    ...CLOUD.map((s) => save(s, true)),
    ...(query.has("consoles") ? consoleSaves() : []),
  ];

  /** Named by their shared path, as the engine tracks them. */
  function consoleSaves(): api.TrackedSave[] {
    const kept: Record<string, string> = {
      snes:
        "Super Metroid|Chrono Trigger|EarthBound|Donkey Kong Country|Zelda - A Link to the Past|Final Fantasy VI|" +
        "Super Mario World|Star Fox|F-Zero|Secret of Mana|Kirby Super Star|Mega Man X|Super Mario Kart|Terranigma",
      gba: "Pokemon Emerald|Metroid Fusion|Golden Sun|Advance Wars|Zelda - The Minish Cap|Fire Emblem",
      psx: "Metal Gear Solid|Final Fantasy IX|Castlevania - SotN|Crash Bandicoot 2",
    };
    return Object.entries(kept).flatMap(([dir, titles], c) =>
      titles.split("|").map((title, i) => {
        const slug = `emu-${dir}-${title.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
        const paused = c === 0 && i === 6;
        const seed: Seed = [slug, 120 + c * 900 + i * i * 400, 31 - i * 2, [8, 8, 32, 2][i % 4] / 1024, 0, { paused }];
        return { ...save(seed, false), local_path: `D:\\RetroBat\\saves\\${dir}\\${title} (USA).*` };
      }),
    );
  }

  // Each folder's versions, kept so what is pinned, secured or named stays so.
  const versionLists = new Map<string, api.SnapshotEntry[]>();
  function versionsOf(id: string): api.SnapshotEntry[] {
    const t = tracked.find((s) => s.save_id === id);
    const head = t?.cloud_version_num ?? 0;
    let list = versionLists.get(id);
    if (!list) {
      // The second folder is the mods: other versions, further apart.
      const every = t?.slot === 2 ? 3700 : 700;
      list = Array.from({ length: Math.min(head, 15) }, (_, i) => ({
        version_num: head - i,
        file_count: 3,
        total_size_bytes: Math.round((t?.local_size_bytes ?? 1_000_000) * (1 - i * 0.013)),
        is_pinned: false,
        pin_order: null,
        name: null,
        keeper: false,
        device_name: i % 3 ? "Steam Deck" : "Windows",
        created_at: ago(5 + i * every),
        deleted_at: null,
        // The oldest ones, from before the server worked this out, have none.
        insight:
          i > 11
            ? null
            : { v: 1, src: "generic", c: 1 + ((i * 5) % 7), r: i % 5 === 4 ? 2 : undefined, d: (i % 4 ? 1 : -1) * (i + 1) * 310_000 },
      }));
      versionLists.set(id, list);
    }
    return list;
  }

  const versionCaps = new Map<string, number | null>();
  const fileRules = new Map<string, api.FileRules>();

  const playtime = (() => {
    const by_game: Record<string, number> = {};
    const daily: Record<string, Record<string, number>> = {};
    const all = [...TRACKED, ...CLOUD].map((s) => [s[0], s[4], s[1]] as const);
    for (const [slug, hours] of PLAYED.map((p) => [p[0], p[2]] as const)) by_game[slug] = hours * H;
    for (const [slug, hours, min] of all) {
      by_game[slug] = hours * H;
      if (min !== null && min < 14 * 1440) {
        for (let i = 0; i < 14; i += 2 + (slug.length % 3)) {
          const d = day(Math.floor(min / 1440) + i);
          (daily[d] ??= {})[slug] = ((slug.length * 37 + i * 53) % 150) * 60 + 600;
        }
      }
    }
    (daily[day(5)] ??= {})["r-e-p-o"] = 2 * H;
    // A year of evenings for the Stats calendar: most days something, a few
    // long weekends, the odd week away.
    const regulars = all.slice(0, 7).map((g) => g[0]);
    for (let i = 14; i < 340; i++) {
      const r = (i * 7919) % 101;
      if (r < 38 || Math.floor(i / 7) % 9 === 4) continue;
      const slug = regulars[(i * 13) % regulars.length];
      (daily[day(i)] ??= {})[slug] = ((r * 37) % 240) * 60 + 20 * 60;
    }
    // Two runs of days for a game's own stats: one in the summer, one still going.
    for (const i of [0, 1, 2, 3, 130, 131, 132, 133, 134, 135, 136]) (daily[day(i)] ??= {})["cyberpunk-2077"] = (50 + ((i * 31) % 90)) * 60;
    const days: Record<string, number> = {};
    for (const [d, games] of Object.entries(daily)) days[d] = Object.values(games).reduce((a, b) => a + b, 0);
    return { days, by_game, daily_by_game: daily, total_secs: Object.values(by_game).reduce((a, b) => a + b, 0) };
  })();

  // How each game starts, as `hoard launch show` would answer. Steam is
  // "open" until a change asks to close it, to walk the close-and-apply path.
  const baseConfig = (): api.LaunchConfig => ({
    program: null,
    args: "",
    env: {},
    gamemode: false,
    mangohud: false,
    fpsLimit: null,
    gamescope: false,
    gamescopeWidth: null,
    gamescopeHeight: null,
    gamescopeFullscreen: false,
    proton: { wayland: false, wined3d: false, nvapi: false, noEsync: false, noFsync: false, log: false },
    before: null,
    after: null,
    cloudFirst: true,
  });
  const launches: Record<string, api.LaunchConfig> = {
    factorio: { ...baseConfig(), program: "/home/player/Games/factorio/bin/x64/factorio", args: "--disable-audio" },
  };
  type SteamMock = {
    line: string;
    wrapped: boolean;
    tool: string | null;
    waiting?: { runner: boolean | null; proton: string | null } | null;
  };
  const steamSide: Record<string, SteamMock> = {};
  let steamOpen = true;
  const COMPAT = [
    { name: "proton_experimental", label: "Proton - Experimental" },
    { name: "proton_10", label: "Proton 10.0" },
    { name: "proton_9", label: "Proton 9.0" },
    { name: "GE-Proton10-25", label: "GE-Proton10-25" },
  ];
  // PEAK came from Epic through Heroic; R.E.P.O. sits in a folder of its own.
  /** GE-Proton and umu for Settings › Proton: an older GE-Proton put there by
 *  hand, and a download that moves 90 MB per look. */
let mockAi = {
  every_minutes: 1440,
  saves_mode: query.has("welcome") ? "judge" : "detector",
  saves_build: 202612173,
  process_enabled: true,
  process_build: 202612172,
  compress_enabled: true,
  compress_build: 202612162,
  checked_at: Math.floor(Date.now() / 1000) - 3 * 3600,
};

const COMPAT_LATEST: api.CompatTools["latest"] = [
  { kind: "ge-proton", version: "GE-Proton11-16", bytes: 598727793, published: "2026-12-01T01:15:25Z" },
  { kind: "umu", version: "1.4.4", bytes: 430080, published: "2026-07-25T00:25:27Z" },
];
let compatHere: api.CompatTools["installed"] = [
  {
    kind: "ge-proton",
    version: "GE-Proton10-25",
    path: "/home/me/.local/share/Steam/compatibilitytools.d/GE-Proton10-25",
    by_hoard: false,
  },
];
let compatJob: NonNullable<api.CompatTools["job"]> | null = null;

const STORES: Record<string, api.StoreGame> = {
    peak: {
      store: "epic",
      via: "heroic",
      id: "Peak",
      name: "PEAK",
      install_dir: "/home/player/Games/Heroic/PEAK",
      exe: "/home/player/Games/Heroic/PEAK/PEAK.exe",
      uri: "heroic://launch?appName=Peak&runner=legendary",
    },
  };
  const FOUND: Record<string, api.Candidate[]> = {
    peak: [
      { path: "/home/player/Games/Heroic/PEAK/PEAK.exe", score: 60, native: false },
      { path: "/home/player/Games/Heroic/PEAK/UnityCrashHandler64.exe", score: -55, native: false },
    ],
    "r-e-p-o": [
      { path: "/home/player/Games/REPO/REPO.exe", score: 45, native: false },
      { path: "/home/player/Games/REPO/REPO_Data/Plugins/x86_64/steam_api64.exe", score: -10, native: false },
    ],
  };
  function gameLaunch(slug: string): api.GameLaunch {
    const config = launches[slug] ?? baseConfig();
    const det = DETECTED.find(([s]) => s === slug);
    const appId = det ? Number(det[2]) : null;
    const store = STORES[slug] ?? null;
    const found = FOUND[slug] ?? [];
    const automatic: api.Opener =
      appId != null
        ? { kind: "steam", app_id: appId, installed: true }
        : store
          ? { kind: "store", store: store.store, via: store.via, name: store.name, uri: store.uri, exe: store.exe }
          : found[0] && found[0].score >= 20
            ? { kind: "program", program: found[0].path, wine: found[0].path.endsWith(".exe"), guessed: true }
            : { kind: "nothing" };
    const opener: api.Opener = config.program
      ? { kind: "program", program: config.program, wine: config.program.endsWith(".exe"), guessed: false }
      : automatic;
    const side = (steamSide[slug] ??= { line: appId === 377160 ? "-skipintro %command%" : "", wrapped: false, tool: null });
    return {
      slug,
      name: det?.[1] ?? store?.name ?? slug,
      config,
      opener,
      automatic,
      install_dir: det
        ? `/home/player/.steam/steam/steamapps/common/${det[1]}`
        : (store?.install_dir ?? (found[0] ? found[0].path.replace(/\/[^/]+$/, "") : null)),
      prefixes: appId != null ? [{ kind: "proton", root: `/home/player/.steam/steam/steamapps/compatdata/${appId}/pfx`, steam_id: appId }] : [],
      steam: appId != null
        ? { launch_options: side.line, wrapped: side.wrapped, compat_tool: side.tool, compat_tools: COMPAT, running: steamOpen, waiting: side.waiting ?? null, open_games: side.waiting ? ["Rust"] : [] }
        : null,
      steam_app_id: appId ?? (slug === "r-e-p-o" ? 3241660 : null),
      store,
      candidates: found,
      tools: { gamemode: true, mangohud: true, gamescope: false, wine: true, umu: false },
      os: "linux",
    };
  }

  // Newest first, one of each shape the service sends.
  let notices = (
    [
      [4, "ai", "warn", "doki-doki-literature-club", "Ariadne dejó de seguirlo", "Le pareció que esa carpeta no tiene partidas. Las versiones que tienes se conservan.", "track_again"],
      [17, "backups", "ok", "factorio", "Copia guardada", "v25 (96 MB)", "see_version", 25],
      [31, "folders", "warn", "celeste", "Su carpeta ya no está", "Estaba aquí: ~/.local/share/Celeste/Saves. No habrá copias nuevas hasta que vuelva o elijas otra.", "pick_folder"],
      [95, "restores", "ok", "hades", "Partida descargada de la nube", "v31 (2 MB)", "see_version", 31],
      [170, "games", "info", "hades", "Juego cerrado", "", "open_game"],
      [242, "games", "info", "hades", "Juego iniciado", "", "open_game"],
      [260, "ai", "info", "planet-s", "Ariadne empezó a seguirlo", "Encontró partidas en ~/.config/planet-s/saves.", "open_game"],
      [1500, "problems", "error", "satisfactory", "La copia falló (reintentando)", "El servidor tardó demasiado en responder", "open_game"],
      [1560, "folders", "warn", null, "38 juegos se han quedado sin carpeta", "Estaba aquí: /run/media/roms/saves. No habrá copias nuevas hasta que vuelva o elijas otra.", null],
      [2900, "updates", "info", null, "Hay una actualización esperando", "Hoard 2.0.0 está descargada. Abre Hoard para instalarla; tu sistema te pedirá permiso.", null],
      ...Array.from({ length: 30 }, (_, i) => [
        3000 + i * 45, "backups", "ok", i % 2 ? "stardew-valley" : "factorio", "Copia guardada", `v${24 - Math.floor(i / 2)} (5 MB)`, "see_version", 24 - Math.floor(i / 2),
      ]),
    ] as [number, string, string, string | null, string, string, string | null, number?][]
  ).map(([minutes, topic, level, slug, title, detail, action, version], i) => ({
    id: 100 - i,
    at: new Date(Date.now() - minutes * 60_000).toISOString(),
    topic,
    level,
    name: slug ?? (topic === "folders" ? "Tetris, Zelda, Metroid…" : ""),
    title,
    detail,
    save_id: slug ? `save-${slug}` : null,
    game_slug: slug,
    label: null,
    version: version ?? null,
    action,
  }));

  const prefs = {
    close_to_tray: true,
    system_titlebar: false,
    notify_on_success: false,
    notify_on_failure: true,
    notify_on_restore_success: true,
    notify_on_restore_failure: true,
    notify_on_game_activity: false,
    notify_on_update: true,
    notify_on_tracking: true,
    autostart: true,
    start_minimised: false,
    seen_tray_hint: true,
    anonymous_telemetry: query.has("welcome") && !query.has("nodiag"),
    ai_notice_seen: !query.has("welcome"),
    wrapple_telemetry: true,
    language: null,
    auto_restore: true,
    global_sync: true,
    manual_only: false,
    automatic_mode: true,
    automatic_scan_interval_secs: 3600,
    automatic_backup_interval_secs: 300,
    auto_track_max_folder_mb: 500,
    conflict_retention_days: 30,
    cloud_savings_mode: false,
    live_activity_visible: false,
    steam_games: (query.get("steam") ?? "both") as api.SteamSaves,
  };

  // Steam's choices, as the service settles them: Celeste is one whose cloud the
  // catalogue names and Steam never uploaded. `?steam=steam` starts on Steam.
  const steamChoices: Record<string, api.SteamSaves> = {};
  const copiedBySteam = (slug: string) => STEAM_CLOUD.includes(slug) && slug !== "celeste";
  function settleSteam(): void {
    for (const t of tracked) {
      const own = steamChoices[t.game_slug];
      const steams = own ? own === "steam" : prefs.steam_games === "steam" && copiedBySteam(t.game_slug);
      if (steams && !t.paused) Object.assign(t, { paused: true, left_to_steam: true });
      else if (!steams && t.left_to_steam) Object.assign(t, { paused: false, left_to_steam: false });
    }
  }
  settleSteam();

  let serviceOn = true;
  let ignored = ["wallpaper-engine", "lossless-scaling"];

  const account = {
    user_id: "mock",
    email: "player@example.com",
    display_name: "Player",
    avatar_url: null,
    plan: "free",
    created_at: ago(90 * 1440),
    storage_used_bytes: 1.2e9,
    storage_limit_bytes: 5e9,
    devices_used: 2,
    devices_limit: 3,
    saves_used: 16,
    saves_limit: 100,
    version_history_forever: false,
    max_save_size_bytes: 1024 ** 3,
    save_size_min_bytes: 1024 ** 3,
    save_size_max_bytes: 1.5 * 1024 ** 3,
    storage_status: "ok",
    bandwidth_quota_bytes: 5e9,
    bandwidth_window_secs: 900,
    subscription_status: null,
  };

  const caps = { auto: 20 as number | null, manual: 5 as number | null };
  // The tour is already seen for this made-up account unless asked for.
  // So is the welcome window, unless `?welcome`.
  const store = new Map<string, unknown>([
    ...(query.has("tour") ? [] : [["tour_seen_for", query.has("selfhosted") ? "self:http://192.168.1.20:8080#mock" : "cloud:mock"] as const]),
    ...(query.has("welcome") ? [] : [["welcome_seen", "2.0"] as const]),
  ]);

  // Pictures picked in the shop, by cover key (`|bg` for a background), drawn
  // from Steam the way Rust would draw the downloaded copy.
  const ownArt = new Map<string, string>();
  const ownKey = (args: Record<string, unknown>) => `${String(args.key)}${args.background ? "|bg" : ""}`;
  const fromSteam = async (url: string) => (await fetch(url)).arrayBuffer();

  async function stage(key: string, tune: StagePicture): Promise<ArrayBuffer> {
    const port = await import("./stagePort");
    const own = ownArt.get(`${key}|bg`);
    if (own) return port.makeStage(await fromSteam(own), tune);
    const wide = await cover(key.replace(/^slug-/, "slug-_hero/")).catch(() => null);
    if (wide) return port.makeStage(wide, tune);
    return port.makeCoverStage(await cover(key), tune);
  }

  async function cover(key: string): Promise<ArrayBuffer> {
    const own = ownArt.get(key);
    if (own) return fromSteam(own);
    const slug = key.replace(/^slug-/, "");
    const res = await fetch(`/mock-covers/${slug}.jpg`);
    if (!res.ok) throw new Error("no cover");
    return res.arrayBuffer();
  }

  // `?starting`: the engine has not come up yet, with no reason and no error,
  // as while it checks the session on a bad network.
  const engine = () =>
    query.has("starting")
      ? { running: false, watched_count: 0, reason: "unknown", last_error: null }
      : { running: true, watched_count: tracked.length };

  function handle(cmd: string, args: Record<string, unknown> = {}): unknown {
    switch (cmd) {
      case "current_user":
      case "refresh_quota":
        return query.has("selfhosted")
          ? {
              user_id: "mock",
              username: "player",
              is_admin: true,
              server_url: "http://192.168.1.20:8080",
              storage_used_bytes: 1.1e9,
              storage_quota_bytes: 0,
            }
          : null;
      case "is_logged_in":
        return query.has("selfhosted");
      case "cloud_export_status":
        return {
          job_id: "mock-export",
          status: "done",
          requested_at: ago(60 * 5),
          size_bytes: 1.1e9,
          expires_at: new Date(Date.now() + 6 * 86_400_000).toISOString(),
          download_url: "https://example.com/export.zip",
          error: null,
        };
      case "cloud_current_account":
      case "cloud_refresh_account":
        return query.has("selfhosted") ? null : account;
      case "get_prefs":
        return prefs;
      case "set_global_sync":
        prefs.global_sync = !!args.enabled;
        return prefs;
      case "set_automatic_mode":
        prefs.automatic_mode = !!args.enabled;
        return prefs;
      case "set_live_activity_visible":
        prefs.live_activity_visible = !!args.visible;
        return prefs;
      case "window_titlebar":
        return { own: query.has("frame"), toggleable: true };
      case "window_paints_on_cpu":
        return query.has("cpu");
      case "set_sync_mode":
        prefs.manual_only = args.mode === "manual";
        if (args.mode !== "manual") prefs.global_sync = args.mode === "full_sync";
        return prefs;
      case "save_prefs":
        Object.assign(prefs, args.prefs);
        settleSteam();
        return prefs;
      case "mark_ai_notice_seen":
        prefs.ai_notice_seen = true;
        return null;
      case "set_notification_switch": {
        const field = {
          backup_success: "notify_on_success",
          backup_problems: "notify_on_failure",
          restore_success: "notify_on_restore_success",
          restore_problems: "notify_on_restore_failure",
          game_activity: "notify_on_game_activity",
          updates: "notify_on_update",
          tracking: "notify_on_tracking",
        }[String(args.switch)];
        if (field) Object.assign(prefs, { [field]: !!args.enabled });
        return null;
      }
      case "notice_log":
        return notices.map((n) => ({ ...n }));
      case "clear_notice_log":
        notices = [];
        return null;
      case "undo_notice": {
        const undone = notices.find((n) => n.id === args.id);
        if (undone) undone.action = "open_game";
        return null;
      }
      case "app_autostart_available":
        return true;
      case "is_autostart_enabled":
        return prefs.autostart;
      case "set_autostart":
        prefs.autostart = !!args.enabled;
        return prefs.autostart;
      case "app_install_channel":
        return { kind: "appimage", detail: "~/Applications/Hoard.AppImage" };
      case "service_autostart_state":
      case "set_service_autostart":
        serviceOn = cmd === "set_service_autostart" ? !!args.enabled : serviceOn;
        return { enabled: serviceOn, manager: "systemd --user", unit: "hoardd.service" };
      case "catalog_status":
        return { games: 18_412, has_runtime_override: true, updated_at: Math.floor(Date.now() / 1000) - 3 * 86_400 };
      case "list_ignored_slugs":
        return ignored;
      case "list_save_presets":
        return ["standard", "short_session", "backup_only", "data_saver"];
      case "save_file_types":
        return {
          rows: [
            { ext: "sl2", files: 1, bytes: 28_400_000, auto: "save", copies: 0, left_out: 0, reason: null },
            { ext: "bak", files: 1, bytes: 28_400_000, auto: "copy", copies: 0, left_out: 0, reason: "dump" },
            { ext: "ini", files: 2, bytes: 4_100, auto: "save", copies: 0, left_out: 0, reason: "game" },
            { ext: "log", files: 6, bytes: 912_000, auto: "off", copies: 0, left_out: 0, reason: "junk" },
          ],
          rules: fileRules.get(String(args.localPath)) ?? {},
          single_file: false,
        };
      case "save_files_of_type": {
        const skipped = fileRules.get(String(args.localPath))?.skip ?? [];
        return {
          files: (typeFiles[String(args.ext)] ?? []).map(([path, bytes]) => ({ path, bytes, skipped: skipped.includes(path) })),
          more: 0,
        };
      }
      case "list_excluded_scan_paths":
        return excluded;
      case "exclude_scan_path":
        excluded = [...new Set([...excluded, String(args.path)])].sort();
        return null;
      case "unexclude_scan_path":
        excluded = excluded.filter((p) => p !== args.path);
        return null;
      case "plugin:dialog|open":
        return query.get("pick") ?? SHARED;
      case "scan_folder":
        return [];
      case "advise_track_folder":
        return { kind: null, keeps_catalog_saves: false, suggestions: [] };
      case "shared_folder_games":
        return args.path === SHARED ? sharedGames : [];
      case "add_shared_games": {
        const games = args.games as typeof sharedGames;
        const saves = games.map((g) => ({
          ...save([g.slug, 0, 1, g.bytes / 1024 / 1024, 0], false),
          local_path: g.path,
        }));
        tracked.push(...saves);
        sharedGames = sharedGames.filter((g) => !games.some((n) => n.path === g.path));
        return { saves, failed: [] };
      }
      case "home_of_shared_save":
        return null;
      case "save_file_rules":
        return fileRules.get(String(args.localPath)) ?? {};
      case "set_save_file_rules": {
        const t = tracked.find((s) => s.save_id === args.saveId);
        if (t)
          fileRules.set(t.local_path, {
            include: args.include as string[],
            exclude: args.exclude as string[],
            skip: args.skip as string[],
          });
        return null;
      }
      case "set_save_preset": {
        const t = tracked.find((s) => s.save_id === args.saveId) as { preset: string | null } | undefined;
        if (t) t.preset = args.preset as string | null;
        return null;
      }
      case "set_save_local_path": {
        const t = tracked.find((s) => s.save_id === args.saveId);
        if (t) t.local_path = String(args.newPath);
        return null;
      }
      case "get_save_version_cap":
      case "set_save_version_cap": {
        if (query.has("oldserver") || query.has("selfhosted")) return null;
        const id = String(args.saveId);
        const next = args.maxVersions as number | null;
        const extra = versionsOf(id).filter((v) => !v.is_pinned).length - (next ?? Infinity);
        const pruned = cmd === "set_save_version_cap" ? Math.max(0, extra) : 0;
        if (cmd === "set_save_version_cap" && !args.dryRun) {
          versionCaps.set(id, next);
          const going = new Set(
            versionsOf(id)
              .filter((v) => !v.is_pinned)
              .slice(-pruned || Infinity)
              .map((v) => v.version_num),
          );
          versionLists.set(id, versionsOf(id).filter((v) => !going.has(v.version_num)));
        }
        const own = versionCaps.has(id) ? versionCaps.get(id)! : 20;
        return { max_versions: own, chosen: versionCaps.has(id), account_max_versions: null, pruned };
      }
      case "ignore_detected_game": {
        const slug = args.slug as string;
        ignored = [...ignored, slug].sort();
        const here = tracked.filter((t) => t.game_slug === slug && !t.orphan);
        for (const t of here) Object.assign(t, { orphan: true, local_path: "", local_size_bytes: null, local_version_num: null });
        return here.length;
      }
      case "unignore_detected_game":
        ignored = ignored.filter((s) => s !== args.slug);
        return null;
      case "check_for_updates":
        return { client: { current: "1.3.1", latest: "1.3.1", available: false, error: null }, server: null };
      case "list_tracked_saves":
        return tracked;
      // `?offline`: the server never answers, as on the Windows machine of
      // 07-12-2026. The Collection shows this machine's games and the stand-in
      // for the cloud's.
      case "list_library":
        return query.has("offline")
          ? { saves: tracked.filter((t) => !t.orphan), server: false }
          : { saves: tracked, server: true };
      case "list_local_saves":
        return tracked.filter((t) => !t.orphan).map((t) => ({ ...t, local_size_bytes: null }));
      // `&others=N`: how many other machines keep the save.
      case "save_places": {
        const save = args.save as { game_slug: string };
        const hours = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();
        const all: api.SavePlace[] = [
          { device_name: "steamdeck", device_kind: "steamdeck", os: "linux", path: `~/.local/share/Steam/steamapps/compatdata/1086940/pfx/drive_c/users/steamuser/Saved Games/${save.game_slug}`, version_num: 24, version_at: hours(2) },
          { device_name: "PC-SALON", device_kind: "desktop", os: "windows", path: `~\\Saved Games\\${save.game_slug}`, version_num: 22, version_at: hours(30) },
          { device_name: "MacBook", device_kind: "desktop", os: "macos", path: `~/Library/Application Support/${save.game_slug}`, version_num: 19, version_at: null },
          { device_name: "ROG Ally", device_kind: "desktop", os: "windows", path: `D:\\Saves\\${save.game_slug}`, version_num: 18, version_at: hours(90) },
          { device_name: "work-pc", device_kind: "desktop", os: "windows", path: `~\\AppData\\Roaming\\${save.game_slug}`, version_num: null, version_at: null },
        ].map((d, i) => ({ device_id: String(i), ...d }));
        return all.slice(0, Number(query.get("others") ?? 2));
      }
      case "untrack_save": {
        const t = tracked.find((s) => s.save_id === args.saveId);
        if (t) Object.assign(t, { orphan: true, local_path: "", local_size_bytes: null, local_version_num: null });
        return null;
      }
      case "delete_save_completely": {
        const at = tracked.findIndex((s) => s.save_id === args.saveId);
        if (at >= 0) tracked.splice(at, 1);
        return null;
      }
      case "set_save_paused": {
        const t = tracked.find((s) => s.save_id === args.saveId);
        if (t?.left_to_steam && !args.paused) steamChoices[t.game_slug] = "both";
        if (t) Object.assign(t, { paused: !!args.paused, left_to_steam: false });
        return null;
      }
      case "cached_detection":
        return {
          games: DETECTED.filter(([slug]) => !ignored.includes(slug)).map(([slug, name, appId]) => ({
            slug,
            display_name: name,
            found_paths: [`~/.steam/steam/steamapps/compatdata/${appId}/pfx/drive_c/users/steamuser/Saved Games/${name}`],
            confidence: "high",
            path_confidences: ["high"],
            source: "steam_library",
            steam_app_id: appId,
            install_dir: `~/.steam/steam/steamapps/common/${name}`,
          })),
          catalog_size: 18000,
          steam_apps_found: 40,
          scanned_at_ms: Date.now() - 600_000,
        };
      // Enough other games for the link window to show its search box.
      case "detected_paths_for_game": {
        const folder = (name: string) => `C:\\Users\\player\\Documents\\My Games\\${name}\\Saves`;
        const other = ["Fallout 4", "Lethal Company", "Kerbal Space Program", "Terraria", "Valheim", "Subnautica", "Offworld Trading Company"];
        return {
          game_slug: String(args.gameSlug),
          paths: [{ path: folder("Anno 1800"), confidence: "high" }],
          candidates: other.map((name) => ({
            game_slug: name.toLowerCase().replaceAll(" ", "-"),
            display_name: name,
            affinity: 0,
            paths: [{ path: folder(name), confidence: "high" }],
          })),
          scanned_at: ago(12),
        } satisfies api.LocalDetection;
      }
      case "list_playtime_games":
        return PLAYED.filter(([slug]) => !ignored.includes(slug)).map(([slug, name]) => ({ slug, display_name: name, excluded: false }));
      case "list_playtime":
        return playtime;
      // The other devices' hours too: a third more of each game.
      case "cloud_sync_playtime": {
        const more = (o: Record<string, number>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, Math.round(v * 1.33)]));
        return {
          ...playtime,
          days: more(playtime.days),
          by_game: more(playtime.by_game),
          daily_by_game: Object.fromEntries(Object.entries(playtime.daily_by_game).map(([d, g]) => [d, more(g)])),
        };
      }
      case "list_version_counts":
        return Object.fromEntries(tracked.map((t) => [t.save_id, t.cloud_version_num ?? 0]));
      case "get_max_versions":
        return args.manual ? caps.manual : caps.auto;
      case "preview_max_versions":
        return (args.maxVersions as number) < 20 ? 7 : 0;
      case "set_max_versions":
        if (args.manual) caps.manual = args.maxVersions as number | null;
        else caps.auto = args.maxVersions as number | null;
        return null;
      case "list_save_snapshots":
        return versionsOf(String(args.saveId)).filter((v) => args.includeDeleted || !v.deleted_at);
      case "save_snapshot_detail":
        return new Promise((ok) =>
          setTimeout(
            () =>
              ok({
                files: [
                  { relative_path: "ManualSave-12/sav.dat", size_bytes: 8_400_000 },
                  { relative_path: "ManualSave-12/metadata.9.json", size_bytes: 41_000 },
                  { relative_path: "user.gls", size_bytes: 1_300 },
                ],
              }),
            300,
          ),
        );
      case "delete_snapshot": {
        const id = String(args.saveId);
        const others = (v: api.SnapshotEntry) => v.version_num !== args.version;
        versionLists.set(
          id,
          query.has("selfhosted")
            ? versionsOf(id).map((v) => (others(v) ? v : { ...v, deleted_at: ago(0) }))
            : versionsOf(id).filter(others),
        );
        return null;
      }
      case "undelete_snapshot": {
        const id = String(args.saveId);
        versionLists.set(id, versionsOf(id).map((v) => (v.version_num === args.version ? { ...v, deleted_at: null } : v)));
        return null;
      }
      case "has_version_marks":
        return !location.search.includes("oldserver");
      case "set_version_marks": {
        const id = String(args.saveId);
        const next = withMarks(versionsOf(id), Number(args.version), args.marks as api.VersionMarks);
        versionLists.set(id, next);
        return null;
      }
      // A restore that takes a second and a half, with a safety copy made
      // first: what the game page's Restore button shows while it waits.
      case "restore_snapshot": {
        const t = tracked.find((s) => s.save_id === args.saveId);
        const safety = args.backupFirst && t ? (t.cloud_version_num ?? 0) + 1 : null;
        if (t && safety) t.cloud_version_num = safety;
        return new Promise((ok) => setTimeout(() => ok({ files_extracted: 3, safety_version: safety }), 1500));
      }
      case "cover_bytes":
        return cover(String(args.key));
      case "art_search":
        return mockArtSearch(String(args.query));
      case "art_screenshots":
        return mockArtScreenshots(Number(args.appId));
      case "art_size":
        return mockArtSize(String(args.url));
      // The three models as on a real Windows machine; a check finds nothing new
      // after a second, as it would with every model current.
      case "ai_status":
        return mockAi;
      case "ai_check":
        return new Promise((done) =>
          setTimeout(() => {
            mockAi = { ...mockAi, checked_at: Math.floor(Date.now() / 1000) };
            done({ installed: [], status: mockAi });
          }, 1000),
        );
      case "set_custom_cover_from_url":
        ownArt.set(ownKey(args), String(args.url));
        return null;
      // Where the real one would save it (`save_art_copy`); nothing is written.
      case "save_art_copy":
      case "save_current_art":
        return `/home/demo/Imágenes/Hoard/${String(args.name)}.jpg`;
      case "has_custom_cover":
        return ownArt.has(ownKey(args));
      case "remove_custom_cover":
        ownArt.delete(ownKey(args));
        return null;
      case "check_steamgriddb_key":
        return String(args.key) !== "bad";
      case "forget_adult_art":
      case "retry_missing_art":
        return 0;
      // The art behind the app, from `_hero/` under the same covers folder,
      // made the way Rust makes it; the cover in its place for a game with
      // none, as in the app.
      case "hero_bytes":
        return stage(String(args.key), STAGE_DEFAULTS.picture);
      case "hero_bytes_tuned":
        return stage(String(args.key), args.tune as StagePicture);
      case "hero_warm":
        return null;
      case "hotkey_bind":
      case "hotkey_toggle":
        return null;
      case "logs_path":
        return "~/.cache/hoard/logs";
      case "tail_logs":
        return logLines;
      case "agent_status":
        return [
          {
            save_id: "factorio-1",
            display_name: "Factorio",
            path: "~/.local/share/factorio/saves",
            watcher_armed: true,
            process_running: true,
            last_fs_event_at: ago(0.2),
            next_scheduled_backup_at: new Date(Date.now() + 45_000).toISOString(),
          },
          {
            save_id: "hades-1",
            display_name: "Hades",
            path: "~/.local/share/Steam/steamapps/compatdata/1145360/pfx/drive_c/users/steamuser/Documents/Saved Games/Hades",
            watcher_armed: false,
            process_running: false,
            last_fs_event_at: ago(60 * 5),
            next_scheduled_backup_at: null,
          },
        ];
      case "detection_diagnostics":
        return {
          slug: String(args.slug),
          attempts: [
            {
              kind: "manifest",
              template: "<home>/.local/share/factorio/saves",
              expanded: ["/home/you/.local/share/factorio/saves"],
              kept: ["/home/you/.local/share/factorio/saves"],
              dropped: [],
            },
            {
              kind: "proton",
              template: "<winAppData>/Factorio/saves",
              expanded: [],
              kept: [],
              dropped: [{ path: "~/.steam/steam/steamapps/compatdata/427520/pfx/.../Factorio/saves", reason: "missing" }],
            },
          ],
        };
      case "list_save_mirrors":
        return mirrors;
      case "add_save_mirror":
        mirrors[String(args.saveId)] = [
          ...(mirrors[String(args.saveId)] ?? []),
          { path: String(args.path), status: "in_sync" },
        ];
        return mirrors[String(args.saveId)];
      case "remove_save_mirror":
        mirrors[String(args.saveId)] = (mirrors[String(args.saveId)] ?? []).filter((m) => m.path !== args.path);
        return mirrors[String(args.saveId)];
      case "keep_save_mirror":
        mirrors[String(args.saveId)] = (mirrors[String(args.saveId)] ?? []).map((m) =>
          m.path === args.path ? { ...m, status: "in_sync", sides: null } : m,
        );
        return mirrors[String(args.saveId)];
      case "local_space":
        return {
          conflicts: conflicts.map(([save_id, copies, mb, min]) => ({
            save_id,
            copies,
            bytes: mb * 1e6,
            newest: ago(min).replace(/:/g, "-"),
          })),
          conflicts_bytes: conflicts.reduce((n, c) => n + c[2] * 1e6, 0),
        };
      case "clear_conflicts": {
        const keep = conflicts.filter(([id]) => args.saveId != null && id !== args.saveId);
        const freed = conflicts.filter((c) => !keep.includes(c)).reduce((n, c) => n + c[2] * 1e6, 0);
        conflicts = keep;
        return freed;
      }
      case "set_conflict_retention":
        prefs.conflict_retention_days = Number(args.days);
        return prefs;
      // Steam Cloud by the catalogue for six of them; its mark seen in the
      // folder for two, so the page shows both wordings.
      case "steam_cloud_games":
        return (args.slugs as string[]).filter((s) => STEAM_CLOUD.includes(s));
      case "game_cloud": {
        const slug = String(args.slug);
        const steam = STEAM_CLOUD.includes(slug);
        const seen = ["elden-ring", "hades"].includes(slug)
          ? tracked.filter((t) => t.game_slug === slug).map((t) => t.local_path)
          : [];
        return { steam, steam_seen: seen, steam_copied: copiedBySteam(slug), choice: steamChoices[slug] };
      }
      case "set_steam_saves": {
        const slug = String(args.slug);
        if (args.choice) steamChoices[slug] = args.choice as api.SteamSaves;
        else delete steamChoices[slug];
        settleSteam();
        return null;
      }
      case "game_launch":
        return gameLaunch(String(args.slug));
      case "set_game_launch":
        launches[String(args.slug)] = args.config as api.LaunchConfig;
        return gameLaunch(String(args.slug));
      case "steam_launch_setup": {
        const slug = String(args.slug);
        const side = gameLaunch(slug) && steamSide[slug];
        const make = (runner: unknown, proton: unknown) => {
          if (runner != null) {
            side.wrapped = Boolean(runner);
            side.line = side.wrapped
              ? side.line.includes("%command%")
                ? side.line.replace("%command%", `"/usr/bin/hoard" run --game ${slug} -- %command%`)
                : `"/usr/bin/hoard" run --game ${slug} -- %command%`
              : side.line.replace(/"[^"]*" run --game \S+ -- /, "");
          }
          if (proton != null) side.tool = proton === "" ? null : String(proton);
          side.waiting = null;
        };
        if (!steamOpen || args.closeSteam) {
          make(args.runner, args.proton);
          return gameLaunch(slug);
        }
        const was = side.waiting ?? { runner: null, proton: null };
        const runner = args.runner == null ? was.runner : args.runner === side.wrapped ? null : Boolean(args.runner);
        const proton =
          args.proton == null ? was.proton : args.proton === (side.tool ?? "") ? null : String(args.proton);
        side.waiting = runner == null && proton == null ? null : { runner, proton };
        // `?steam=closes`: the user closes it a few seconds later.
        if (side.waiting && query.get("steam") === "closes") {
          setTimeout(() => side.waiting && make(side.waiting.runner, side.waiting.proton), 6000);
        }
        return gameLaunch(slug);
      }
      case "install_size":
        return DETECTED.some(([s]) => s === args.slug) ? 48_300_000_000 : null;
      case "pick_launch_folder":
        return [{ path: `${String(args.dir)}/${String(args.slug)}.exe`, score: 90, native: false }];
      case "stop_game":
        return { signaled: 1, needs_force: false, denied: false };
      case "list_running_processes":
        return [];
      case "list_emulator_presets": {
        const preset = (id: string, display_name: string, system: string, processes: string[], save_paths: string[]) => ({
          id,
          display_name,
          system,
          processes,
          save_paths,
          splits_per_title: id === "anyps5",
        });
        return [
          preset("pcsx2", "PCSX2", "PlayStation 2", ["pcsx2-qt.exe"], ["~\\Documents\\PCSX2\\memcards"]),
          preset("anyps5", "AnyPS5", "PlayStation 5", [], ["D:\\Juegos\\PS5"]),
        ];
      }
      case "list_emulator_titles":
        return ["Astro Bot", "Demon's Souls", "Returnal"].flatMap((name, i) => {
          const slug = `emu-ps5-${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
          const dirs = i === 0 ? ["_sd", "_sd_mem"] : ["_sd"];
          return dirs.map((dir) => ({ title_id: slug, path: `${String(args.root)}\\${name}\\${dir}`, name, slug }));
        });
      case "launch_game": {
        const g = gameLaunch(String(args.slug));
        if (g.opener.kind === "nothing") throw "no way to open this game yet";
        return {
          how: g.opener.kind === "program" ? "program" : g.opener.kind === "store" ? "launcher" : "steam",
          cloud: "checked",
        };
      }
      case "launch_diagnose": {
        const slug = String(args.slug);
        const findings: api.LaunchFinding[] =
          slug === "r-e-p-o"
            ? [
                {
                  level: "error",
                  code: "crashed_at_start",
                  message: "The last start ended after 3s with code 1",
                  params: { secs: "3", code: "1" },
                },
                {
                  level: "error",
                  code: "missing_dll",
                  message: "Wine could not find MSVCP140.dll",
                  params: { dlls: "MSVCP140.dll" },
                },
              ]
            : [];
        return {
          slug,
          ok: findings.length === 0,
          findings,
          runs: [],
          log: slug === "r-e-p-o" ? "/home/player/.local/state/hoard/logs/games/r-e-p-o.log" : undefined,
        } satisfies api.LaunchDiagnosis;
      }
      case "game_compat": {
        const slug = String(args.slug);
        return {
          protondb:
            slug === "r-e-p-o"
              ? { tier: "platinum", trending: "platinum", reports: 402, url: "https://www.protondb.com/app/3241660" }
              : { tier: "gold", trending: null, reports: 1200, url: "https://www.protondb.com/app/377160" },
          anticheat:
            slug === "warhammer-40-000-space-marine-ii"
              ? { status: "broken", anticheats: ["Easy Anti-Cheat"], url: "https://areweanticheatyet.com/game/x" }
              : null,
        } satisfies api.Compat;
      }
      case "compat_tools": {
        const job = compatJob;
        if (job && job.stage === "download") {
          job.done = Math.min(job.total, job.done + 90e6);
          if (job.done >= job.total) job.stage = "unpack";
        } else if (job && job.stage === "unpack") {
          job.stage = "done";
          compatHere.push({
            kind: job.kind,
            version: job.version,
            path:
              job.kind === "umu"
                ? "/home/me/.local/share/hoard/tools/umu/umu-run"
                : `/home/me/.local/share/Steam/compatibilitytools.d/${job.version}-x86_64`,
            by_hoard: true,
          });
        }
        return {
          supported: true,
          installed: compatHere,
          latest: args.online ? COMPAT_LATEST : [],
          job: job ? { ...job } : null,
          python: true,
          proton_dir: "/home/me/.local/share/Steam/compatibilitytools.d",
        } satisfies api.CompatTools;
      }
      case "compat_install": {
        const kind = args.kind as api.CompatToolKind;
        const rel = COMPAT_LATEST.find((r) => r.kind === kind)!;
        compatJob = { kind, version: rel.version, stage: "download", done: 0, total: rel.bytes, error: null };
        return null;
      }
      case "compat_remove":
        compatHere = compatHere.filter((i) => !(i.kind === args.kind && i.version === args.version));
        return null;
      case "start_agent":
        return engine();
      case "agent_snapshot":
        return {
          status: engine(),
          slots: [],
          rows: [],
          cloud: { status: "online" },
          cloud_retry_in: null,
        };
      case "notifications_backlog":
        return [];
      case "plugin:store|load":
        return 1;
      case "plugin:store|get":
        return [store.get(String(args.key)) ?? null, store.has(String(args.key))];
      case "plugin:store|set":
        store.set(String(args.key), args.value);
        return null;
      default:
        if (!cmd.startsWith("plugin:")) console.debug("[mock] unhandled", cmd);
        return null;
    }
  }

  mockWindows("main");
  // `?lag=300`: each answer is worked out when asked and handed back up to
  // that many milliseconds later, so answers can arrive out of order, as they
  // do from a busy service. What makes a switch's races show here.
  const lag = Number(query.get("lag") ?? 0);
  mockIPC(
    async (cmd, args) => {
      const out = handle(cmd, (args ?? {}) as Record<string, unknown>);
      if (!lag || cmd.startsWith("plugin:")) return out;
      const answer = await out;
      let copy: unknown = answer;
      try {
        copy = structuredClone(answer);
      } catch {
        /* not cloneable: handed back as it is */
      }
      await new Promise((r) => setTimeout(r, Math.random() * lag));
      return copy;
    },
    { shouldMockEvents: true },
  );
}
