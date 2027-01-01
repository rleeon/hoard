import { describe, expect, it } from "vitest";
import type { DetectedGame, TrackedSave } from "../../lib/api";
import { buildGames, countByKind, padLibrary, recency, sortGames, stateOf } from "./model";

function save(slug: string, over: Partial<TrackedSave> = {}): TrackedSave {
  return {
    save_id: `${slug}-${over.slot ?? 1}${over.orphan ? "-o" : ""}`,
    game_slug: slug,
    label: "main",
    name: null,
    slot: 1,
    local_path: `/saves/${slug}`,
    cloud_version_num: 3,
    local_version_num: 3,
    last_backup_at: "2026-12-01T10:00:00Z",
    paused: false,
    total_size_bytes: 1000,
    orphan: false,
    local_size_bytes: 800,
    preset: null,
    allow_device_local: null,
    ...over,
  };
}

function found(slug: string, paths = [`/found/${slug}`]): DetectedGame {
  return {
    slug,
    display_name: slug.toUpperCase(),
    found_paths: paths,
    confidence: "high",
    path_confidences: [],
    source: "steam_library",
    steam_app_id: 42,
  };
}

const none = { detected: [], played: [], playtime: null };

describe("buildGames", () => {
  it("keeps one entry per slug, a folder here winning over the rest", () => {
    const games = buildGames({
      tracked: [save("hades"), save("hades", { slot: 2 }), save("hades", { orphan: true, slot: 3 })],
      detected: [found("hades")],
      played: [{ slug: "hades", display_name: "Hades", excluded: false }],
      playtime: null,
    });
    expect(games).toHaveLength(1);
    expect(games[0].kind).toBe("tracked");
    expect(games[0].saves.map((s) => s.slot)).toEqual([1, 2]);
    expect(games[0].steamAppId).toBe(42);
  });

  it("counts every device's hours, and never fewer than this one's", () => {
    const hours = (by_game: Record<string, number>) => ({ by_game, days: {}, daily_by_game: {} }) as never;
    const games = buildGames({
      ...none,
      tracked: [save("hades"), save("celeste"), save("stray")],
      playtime: hours({ hades: 100, celeste: 50 }),
      allHours: hours({ hades: 300, celeste: 20, stray: 40 }),
    });
    const of = (slug: string) => games.find((g) => g.slug === slug);
    expect([of("hades")?.seconds, of("hades")?.secondsHere]).toEqual([300, 100]);
    expect(of("celeste")?.seconds).toBe(50);
    expect([of("stray")?.seconds, of("stray")?.secondsHere]).toEqual([40, 0]);
  });

  it("brings a game without saves played on another device, unless it was hidden or barely opened", () => {
    const allHours = {
      days: {},
      by_game: { "supremacy-1914": 119, "resources-game": 59, rust: 7200, hades: 300 },
      daily_by_game: { "2026-12-30": { "supremacy-1914": 60 }, "2026-12-31": { "supremacy-1914": 59, rust: 7200 } },
      total_secs: 7678,
    };
    const games = buildGames({ ...none, tracked: [save("hades")], allHours, ignored: ["rust"] });
    expect(games.map((g) => [g.slug, g.kind])).toEqual([
      ["hades", "tracked"],
      ["supremacy-1914", "played"],
    ]);
    const phone = games[1];
    expect(phone.nameless).toBe(true);
    expect([phone.seconds, phone.secondsHere, phone.lastPlayed]).toEqual([119, 0, "2026-12-31"]);
    expect(stateOf(phone, {})).toEqual({ kind: "played", seconds: 119, at: "2026-12-31", dayOnly: true });
  });

  it("names a phone's game by its store page, and any other only for want of a name", () => {
    const slug = "android-com-supercell-clashroyale";
    const phoneNames = { [slug]: "Clash Royale", hades: "not asked", "r-e-p-o": "R.E.P.O." };
    const cloud = buildGames({ ...none, tracked: [save(slug, { orphan: true })], phoneNames });
    expect(cloud[0].catalogName).toBe("Clash Royale");
    const here = buildGames({ ...none, tracked: [save(slug)], detected: [found(slug)], phoneNames });
    expect(here[0].catalogName).toBe("Clash Royale");
    const pc = buildGames({ ...none, tracked: [save("hades"), save("r-e-p-o")], detected: [found("hades")], phoneNames });
    expect(pc.map((g) => [g.catalogName, g.nameless])).toEqual([
      ["HADES", false],
      // Still asked for once it has one: an answer names only what it was asked.
      ["R.E.P.O.", true],
    ]);
    expect(buildGames({ ...none, tracked: [save(slug)] })[0].catalogName).toBeNull();
  });

  it("names an emulator's game by its disc, and by its serial while nobody knows it", () => {
    const [states, unknown, whole] = ["emu-ppsspp-ulus10160-1-03-states", "emu-pcsx2-slus-99999-states", "emu-ppsspp"];
    const phoneNames = { [states]: "Grand Theft Auto: Vice City Stories", [whole]: "not asked" };
    const names = (sources: Parameters<typeof buildGames>[0]) =>
      buildGames({ ...sources, phoneNames }).map((g) => [g.catalogName, g.nameless]);
    expect(names({ ...none, tracked: [], detected: [found(states), found(unknown), found(whole)] })).toEqual([
      ["Grand Theft Auto: Vice City Stories", true],
      [unknown.toUpperCase(), true],
      [whole.toUpperCase(), false],
    ]);
    // Tracked, it has the serial from its path; in the cloud, nothing.
    const here = save(states, { local_path: "/PSP/PPSSPP_STATE/ULUS10160_1.03.*" });
    for (const s of [here, save(states, { orphan: true })]) {
      expect(names({ ...none, tracked: [s] })).toEqual([["Grand Theft Auto: Vice City Stories", true]]);
    }
  });

  it("tells apart the folders an emulator keeps of one game", () => {
    const slugs = ["emu-rpcs3-bcus98111-260212183001", "emu-rpcs3-bcus98111-260213090500", "emu-rpcs3-blus30443data"];
    const phoneNames = { [slugs[0]]: "God of War III", [slugs[1]]: "God of War III", [slugs[2]]: "Demon's Souls" };
    const games = buildGames({ ...none, tracked: slugs.map((s) => save(s, { orphan: true })), phoneNames });
    expect(games.map((g) => g.catalogName)).toEqual([
      "God of War III · BCUS98111-260212183001",
      "God of War III · BCUS98111-260213090500",
      "Demon's Souls",
    ]);
  });

  it("tells a game with a save whether its hours are counted", () => {
    const games = buildGames({
      tracked: [save("hades")],
      detected: [],
      played: [{ slug: "hades", display_name: "Hades", excluded: true, steam_app_id: 1145360 }],
      playtime: null,
    });
    expect(games[0].kind).toBe("tracked");
    expect(games[0].played?.excluded).toBe(true);
    expect(games[0].steamAppId).toBe(1145360);
  });

  it("makes a cloud game of orphans and hands it the folder detection found", () => {
    const [g] = buildGames({ ...none, tracked: [save("celeste", { orphan: true })], detected: [found("celeste")] });
    expect(g.kind).toBe("cloud");
    expect(g.detected?.found_paths).toEqual(["/found/celeste"]);
  });

  it("leaves out a detection with no folder to offer", () => {
    expect(buildGames({ ...none, tracked: [], detected: [found("stray", [])] })).toEqual([]);
  });

  it("reads hours and the last session from the summary", () => {
    const [g] = buildGames({
      tracked: [],
      detected: [],
      played: [{ slug: "peak", display_name: "PEAK", excluded: false }],
      playtime: {
        days: {},
        by_game: { peak: 7200 },
        daily_by_game: { "2026-11-20": { peak: 3600 }, "2026-11-28": { peak: 3600 }, "2026-11-30": { other: 10 } },
        total_secs: 7200,
      },
    });
    expect(g.kind).toBe("played");
    expect(g.seconds).toBe(7200);
    expect(g.lastPlayed).toBe("2026-11-28");
  });
});

describe("stateOf", () => {
  const [g] = buildGames({ ...none, tracked: [save("hades"), save("hades", { slot: 2 })] });

  it("says the most urgent thing of any of its folders", () => {
    expect(stateOf(g, {})).toEqual({ kind: "ok", at: "2026-12-01T10:00:00Z" });
    expect(stateOf(g, { "hades-2": { state: "failed", will_retry: true } }).kind).toBe("failed");
    expect(
      stateOf(g, { "hades-1": { state: "uploading" }, "hades-2": { state: "running" } }).kind,
    ).toBe("running");
  });

  it("is paused only when every folder is", () => {
    const [one] = buildGames({ ...none, tracked: [save("a", { paused: true }), save("a", { slot: 2 })] });
    expect(stateOf(one, {}).kind).toBe("ok");
    const [all] = buildGames({ ...none, tracked: [save("b", { paused: true })] });
    expect(stateOf(all, {}).kind).toBe("paused");
  });

  it("tells a game left to Steam from one paused by hand", () => {
    const left = { paused: true, left_to_steam: true };
    const [steam] = buildGames({ ...none, tracked: [save("c", left), save("c", { ...left, slot: 2 })] });
    expect(stateOf(steam, {}).kind).toBe("steam");
    const [mixed] = buildGames({ ...none, tracked: [save("d", left), save("d", { paused: true, slot: 2 })] });
    expect(stateOf(mixed, {}).kind).toBe("paused");
  });

  it("has no copy yet when nothing was ever backed up", () => {
    const [fresh] = buildGames({ ...none, tracked: [save("new", { last_backup_at: null })] });
    expect(stateOf(fresh, {}).kind).toBe("none");
  });

  it("stays running while a mid-session backup is scheduled, uploading or failed", () => {
    for (const state of ["scheduled", "uploading", "failed"] as const) {
      expect(stateOf(g, { "hades-1": { state, running_since: 1234 } }).kind).toBe("running");
    }
  });

  it("marks playtime-only games as running from their synthetic slot", () => {
    const [online] = buildGames({
      ...none,
      tracked: [],
      played: [{ slug: "rust", display_name: "Rust", excluded: false, steam_app_id: 252490 }],
    });
    expect(online.steamAppId).toBe(252490);
    expect(stateOf(online, { "playtime:rust": { state: "running", running_since: 100 } }).kind).toBe("running");
  });

  it("surfaces logged playtime games even without a played entry", () => {
    const [uninstalled] = buildGames({
      ...none,
      tracked: [],
      playtime: { days: {}, by_game: { rust: 3600 }, daily_by_game: {}, total_secs: 3600 },
    });
    expect(uninstalled.slug).toBe("rust");
    expect(uninstalled.kind).toBe("played");
    expect(uninstalled.seconds).toBe(3600);
  });

  it("does not bring an ignored game back for its hours", () => {
    const playtime = { days: {}, by_game: { rust: 3600, celeste: 60 }, daily_by_game: {}, total_secs: 3660 };
    const games = buildGames({ ...none, tracked: [], playtime, ignored: ["rust"] });
    expect(games.map((g) => g.slug)).toEqual(["celeste"]);
  });
});

describe("sortGames", () => {
  const games = buildGames({
    ...none,
    tracked: [
      save("old", { last_backup_at: "2026-10-01T00:00:00Z", local_size_bytes: 9000 }),
      save("new", { last_backup_at: "2026-12-02T00:00:00Z", local_size_bytes: 10 }),
      save("mid", { last_backup_at: "2026-11-01T00:00:00Z", local_size_bytes: 500 }),
    ],
  });
  const name = (g: { slug: string }) => g.slug;
  const unpinned = () => 0;

  it("puts the latest activity first", () => {
    expect(sortGames(games, "recent", name, unpinned).map((g) => g.slug)).toEqual(["new", "mid", "old"]);
  });

  it("orders by size and by name", () => {
    expect(sortGames(games, "size", name, unpinned).map((g) => g.slug)).toEqual(["old", "mid", "new"]);
    expect(sortGames(games, "name", name, unpinned).map((g) => g.slug)).toEqual(["mid", "new", "old"]);
  });

  it("orders by the hours played on every device", () => {
    const hours = (by_game: Record<string, number>) => ({ days: {}, by_game, daily_by_game: {}, total_secs: 0 });
    const played = buildGames({
      tracked: [save("a"), save("b"), save("c")],
      detected: [],
      played: [],
      playtime: hours({ a: 60, b: 600 }),
      allHours: hours({ a: 6000, b: 600 }),
    });
    expect(sortGames(played, "played", name, unpinned).map((g) => g.slug)).toEqual(["a", "b", "c"]);
  });

  it("keeps pinned games on top whatever the order", () => {
    const pins = ["old"];
    const cmp = (a: string, b: string) => Number(pins.includes(b)) - Number(pins.includes(a));
    expect(sortGames(games, "recent", name, cmp)[0].slug).toBe("old");
  });

  it("lets the backup's exact time decide within a day of sessions", () => {
    const [g] = buildGames({
      tracked: [save("x", { last_backup_at: "2026-12-02T09:00:00Z" })],
      detected: [],
      played: [],
      playtime: { days: {}, by_game: { x: 60 }, daily_by_game: { "2026-12-02": { x: 60 } }, total_secs: 60 },
    });
    expect(recency(g)).toBe(Date.parse("2026-12-02T09:00:00Z"));
    const [onlyPlayed] = buildGames({
      tracked: [],
      detected: [],
      played: [{ slug: "y", display_name: "Y", excluded: false }],
      playtime: { days: {}, by_game: { y: 60 }, daily_by_game: { "2026-12-02": { y: 60 } }, total_secs: 60 },
    });
    expect(recency(onlyPlayed)).toBe(Date.parse("2026-12-02T00:00:00"));
    expect(stateOf(onlyPlayed, {})).toEqual({
      kind: "played",
      seconds: 60,
      at: "2026-12-02",
      dayOnly: true,
    });
  });

  it("orders by exact last_played_ms when recorded", () => {
    const backedUpAt = Date.parse("2026-12-02T09:00:00Z");
    const playedLaterAt = Date.parse("2026-12-02T14:30:00Z");
    const list = buildGames({
      tracked: [save("backed", { last_backup_at: new Date(backedUpAt).toISOString() })],
      detected: [],
      played: [{ slug: "rust", display_name: "Rust", excluded: false }],
      playtime: {
        days: {},
        by_game: { rust: 3600 },
        daily_by_game: { "2026-12-02": { rust: 3600 } },
        last_played_ms: { rust: playedLaterAt },
        total_secs: 3600,
      },
    });
    expect(sortGames(list, "recent", name, unpinned).map((g) => g.slug)).toEqual(["rust", "backed"]);
    expect(stateOf(list.find((g) => g.slug === "rust")!, {})).toEqual({
      kind: "played",
      seconds: 3600,
      at: "2026-12-02T14:30:00.000Z",
      dayOnly: false,
    });
  });

  it("shows the newer play timestamp on tracked games instead of a stale backup date", () => {
    const [g] = buildGames({
      tracked: [save("plan-b-terraform", { last_backup_at: "2026-07-22T10:00:00Z" })],
      detected: [],
      played: [],
      playtime: {
        days: {},
        by_game: { "plan-b-terraform": 16 },
        daily_by_game: { "2026-12-09": { "plan-b-terraform": 16 } },
        total_secs: 16,
      },
    });
    expect(stateOf(g, {})).toEqual({
      kind: "ok",
      at: "2026-12-09",
      via: "played",
      dayOnly: true,
    });
  });

  it("returns null timestamp and zero recency for played games with unknown date", () => {
    const [unknown] = buildGames({
      tracked: [],
      detected: [],
      played: [{ slug: "new-online", display_name: "New Online", excluded: false }],
      playtime: null,
    });
    expect(recency(unknown)).toBe(0);
    expect(stateOf(unknown, {})).toEqual({ kind: "played", seconds: 0, at: null });
  });

  it("lifts running games to the top of recent order beneath pins", () => {
    const pins = ["old"];
    const cmp = (a: string, b: string) => Number(pins.includes(b)) - Number(pins.includes(a));
    expect(sortGames(games, "recent", name, cmp, (g) => g.slug === "mid").map((g) => g.slug)).toEqual([
      "old",
      "mid",
      "new",
    ]);
  });

  it("picks newest backup by parsed instant across timezone offsets", () => {
    const [g] = buildGames({
      ...none,
      tracked: [
        save("tz", { slot: 1, last_backup_at: "2026-12-02T10:30:00+02:00" }),
        save("tz", { slot: 2, last_backup_at: "2026-12-02T09:00:00Z" }),
      ],
    });
    expect(g.lastBackup).toBe("2026-12-02T09:00:00Z");
  });
});

describe("countByKind", () => {
  it("counts every kind and the total", () => {
    const games = buildGames({
      tracked: [save("a"), save("b", { orphan: true })],
      detected: [found("c")],
      played: [{ slug: "d", display_name: "D", excluded: true }],
      playtime: null,
    });
    expect(countByKind(games)).toEqual({ all: 4, tracked: 1, cloud: 1, detected: 1, played: 1, no_store_cloud: 3 });
    // A game Steam Cloud keeps leaves the count; one without saves was never in it.
    const steam = new Set([games.find((g) => g.kind === "tracked")!.slug]);
    expect(countByKind(games, steam).no_store_cloud).toBe(2);
  });
});

describe("padLibrary", () => {
  const games = buildGames({ ...none, tracked: [save("a"), save("b"), save("c")] });

  it("pads to the total with doubles that point at their real game", () => {
    const out = padLibrary(games, 10);
    expect(out).toHaveLength(10);
    expect(out.slice(0, 3)).toEqual(games);
    expect(new Set(out.map((g) => g.slug)).size).toBe(10);
    for (const g of out.slice(3)) {
      expect(g.doubleOf && games.includes(g.doubleOf)).toBe(true);
      expect(g.slug.startsWith(`${g.doubleOf!.slug}~`)).toBe(true);
      expect(g.saves).toBe(g.doubleOf!.saves);
    }
    expect(countByKind(out).all).toBe(10);
  });

  it("leaves the library as it is at 0, below its size, and when empty", () => {
    expect(padLibrary(games, 0)).toBe(games);
    expect(padLibrary(games, 2)).toBe(games);
    expect(padLibrary([], 1000)).toEqual([]);
  });
});
