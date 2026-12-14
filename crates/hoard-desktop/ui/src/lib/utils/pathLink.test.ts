import { describe, expect, it } from "vitest";
import { isSystemPath, splitPaths } from "./pathLink";

describe("isSystemPath", () => {
  it("takes the paths each system prints", () => {
    for (const p of [
      "/home/deck/.local/share/Steam",
      "~",
      "~/Games/saves",
      "C:\\Users\\rl261\\AppData\\Roaming\\Factorio",
      "D:/SteamLibrary/steamapps",
      "\\\\nas\\games\\saves",
    ]) {
      expect(isSystemPath(p), p).toBe(true);
    }
  });

  it("leaves what is printed in the same places but is not one", () => {
    for (const p of ["services.hoard.Hoard", "steam://rungameid/252490", "saves/slot1.sav", "~other/x", "", null, undefined]) {
      expect(isSystemPath(p), String(p)).toBe(false);
    }
  });
});

describe("splitPaths", () => {
  it("cuts a sentence around the paths in it", () => {
    expect(splitPaths("Keep /a/b or /c?", ["/a/b", "/c"])).toEqual([
      { text: "Keep ", path: false },
      { text: "/a/b", path: true },
      { text: " or ", path: false },
      { text: "/c", path: true },
      { text: "?", path: false },
    ]);
  });

  it("picks the longer path where one holds the other", () => {
    expect(splitPaths("In /g/saves/slot now", ["/g/saves", "/g/saves/slot"]).filter((p) => p.path)).toEqual([
      { text: "/g/saves/slot", path: true },
    ]);
  });

  it("gives the sentence back whole when there is no path", () => {
    expect(splitPaths("Nothing here", [null, "relative/dir"])).toEqual([{ text: "Nothing here", path: false }]);
  });
});
