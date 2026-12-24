import { describe, expect, it } from "vitest";

import type { Shelf } from "../api";
import { shelve, type Row } from "./shelves";

type Game = { slug: string; shelf?: Shelf | null };

const snes = (title: string): Game => ({
  slug: `emu-retroarch-snes-${title.toLowerCase()}`,
  shelf: { id: "retroarch-snes", name: "SNES", title },
});
const gba = (title: string): Game => ({
  slug: `emu-retroarch-gba-${title.toLowerCase()}`,
  shelf: { id: "retroarch-gba", name: "Game Boy Advance", title },
});
const pc = (slug: string): Game => ({ slug });

const show = (rows: Row<Game>[]) =>
  rows.map((r) =>
    r.kind === "item" ? r.item.slug : `${r.group.shelf.name} ${r.group.games}`,
  );

describe("shelve", () => {
  it("puts a console's games on one tile, where the first of them was", () => {
    const rows = shelve(
      [pc("celeste"), snes("Mario"), pc("hades"), snes("Zelda"), gba("Metroid"), gba("Kirby")],
      (g) => g,
    );
    expect(show(rows)).toEqual(["celeste", "SNES 2", "hades", "Game Boy Advance 2"]);
  });

  it("leaves a console with one game as that game", () => {
    expect(show(shelve([snes("Mario"), pc("hades")], (g) => g))).toEqual([
      "emu-retroarch-snes-mario",
      "hades",
    ]);
  });

  it("counts a game tracked in two folders once", () => {
    const twice = snes("Mario");
    expect(show(shelve([twice, twice], (g) => g))).toEqual([twice.slug, twice.slug]);
    expect(show(shelve([twice, twice, snes("Zelda")], (g) => g))).toEqual(["SNES 2"]);
  });

  it("keeps a pinned game in sight without taking it off its shelf", () => {
    const pinned = snes("Mario");
    const rows = shelve([pinned, snes("Zelda")], (g) => g, (slug) => slug === pinned.slug);
    expect(show(rows)).toEqual([pinned.slug, "SNES 2"]);
  });

  it("has no tile for a shelf whose games are all pinned", () => {
    const games = [snes("Mario"), snes("Zelda")];
    expect(show(shelve(games, (g) => g, () => true))).toEqual(games.map((g) => g.slug));
  });
});
