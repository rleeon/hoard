import { describe, expect, it } from "vitest";
import { CONSOLES } from "../../lib/utils/format";
import type { TrackedSave } from "../../lib/api";
import { consoleName, consoleOf, foldConsoles, newestOf } from "./consoles";
import { sizeOf, stateOf, type ConsoleGame, type Kind } from "./model";

const game = (slug: string, kind: Kind, backup: string | null, over: Partial<ConsoleGame> = {}): ConsoleGame => ({
  slug,
  kind,
  catalogName: null,
  saves:
    kind === "tracked" || kind === "cloud"
      ? [{ save_id: slug, game_slug: slug, local_size_bytes: 100, last_backup_at: backup } as TrackedSave]
      : [],
  cloudOnly: [],
  detected: null,
  played: null,
  steamAppId: null,
  seconds: 60,
  secondsHere: 60,
  lastPlayed: null,
  lastPlayedMs: null,
  lastBackup: backup,
  ...over,
});

describe("foldConsoles", () => {
  const chrono = game("emu-snes-chrono-trigger", "tracked", "2026-12-20T10:00:00Z");
  const metroid = game("emu-sfc-super-metroid", "tracked", "2026-12-24T10:00:00Z");
  const zelda = game("emu-snes-zelda", "cloud", null);
  const emerald = game("emu-gba-pokemon-emerald", "tracked", "2026-12-01T10:00:00Z");
  const hades = game("hades", "tracked", "2026-12-22T10:00:00Z");
  const astro = game("emu-ps5-astro-bot", "tracked", null);
  const all = [chrono, metroid, zelda, emerald, hades, astro];

  it("gives a console with several games one tile that adds them up", () => {
    const out = foldConsoles(all, () => false);
    expect(out.map((g) => g.slug)).toEqual(["emu-gba-pokemon-emerald", "hades", "emu-ps5-astro-bot", "@snes"]);
    const snes = out[3];
    expect(snes.console?.games).toEqual([chrono, metroid, zelda]);
    expect(snes.catalogName).toBe("Super Nintendo");
    expect(snes.kind).toBe("tracked");
    expect(snes.seconds).toBe(180);
    // What is in the cloud alone takes no room here.
    expect(sizeOf(snes)).toBe(200);
    expect(stateOf(snes, {})).toEqual({ kind: "ok", at: "2026-12-24T10:00:00Z" });
    expect(newestOf(snes)).toBe(metroid);
  });

  it("leaves a pinned game on its own, and a console that has only one more", () => {
    const out = foldConsoles([chrono, metroid], (g) => g === chrono);
    expect(out).toEqual([chrono, metroid]);
  });

  it("says a console is failing when one of its games is", () => {
    const [snes] = foldConsoles([chrono, metroid], () => false);
    const failing = { [metroid.slug]: { state: "failed", will_retry: true } } as never;
    expect(stateOf(snes, failing)).toEqual({ kind: "failed", retrying: true });
  });
});

describe("consoleOf", () => {
  it("knows every console the engine files games under", () => {
    for (const dir of CONSOLES) {
      const id = consoleOf(`emu-${dir}-some-game`);
      expect(id, dir).not.toBeNull();
      expect(consoleName(id!).long).toBeTruthy();
    }
  });

  it("is none for an emulator, a PS5 game or a game of its own", () => {
    for (const slug of ["emu-pcsx2", "emu-ps5-astro-bot", "emu-chrono-trigger", "emu-snes", "chrono-trigger"]) {
      expect(consoleOf(slug), slug).toBeNull();
    }
  });
});
