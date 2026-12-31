import { describe, expect, it } from "vitest";

import { withAccountNames } from "./gameNames";

const name = (game_slug: string, value: string | null) => ({ game_slug, field: "name", value });

describe("withAccountNames", () => {
  it("puts the account's names over the ones here, and clears the ones it cleared", () => {
    const own = { larp: "GTA V", hades: "Hades PC", rust: "Rust!" };
    const looks = [
      name("larp", "GTA VI"),
      name("hades", null),
      { game_slug: "rust", field: "cover", value: "https://a/a.jpg" },
    ];
    const { names, unheard } = withAccountNames(own, looks);
    expect(names).toEqual({ larp: "GTA VI", rust: "Rust!" });
    // A cover says nothing of its name: that one is still to be offered.
    expect(unheard).toEqual([["rust", "Rust!"]]);
  });
});
