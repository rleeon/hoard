import { addMessages, init } from "svelte-i18n";
import { get } from "svelte/store";
import { describe, expect, it, vi } from "vitest";

import en from "../i18n/locales/en.json";
import { askPhoneNames, phoneNames, withAccountNames } from "./gameNames";

const answer = vi.hoisted(() => ({ names: {} as Record<string, string> }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: async () => answer.names }));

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

describe("phoneNames", () => {
  it("says which of a game's two entries is its states", async () => {
    addMessages("en", en);
    await init({ fallbackLocale: "en", initialLocale: "en" });
    const [states, save, phone] = ["emu-ppsspp-ulus10160-1-03-states", "emu-ppsspp-ulus10160s0", "android-united-states"];
    answer.names = { [states]: "GTA", [save]: "GTA", [phone]: "States" };
    await askPhoneNames(Object.keys(answer.names));
    expect(get(phoneNames)).toEqual({ [states]: "GTA (save state)", [save]: "GTA", [phone]: "States" });
  });
});
