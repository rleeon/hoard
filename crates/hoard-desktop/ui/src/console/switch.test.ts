import { describe, expect, it } from "vitest";
import { cssMs } from "./switch";

describe("cssMs", () => {
  it("reads both ways the build writes a time", () => {
    expect(cssMs("180ms", 0)).toBe(180);
    expect(cssMs(" .18s", 0)).toBe(180);
    expect(cssMs(".15s ", 0)).toBe(150);
    expect(cssMs("0ms", 110)).toBe(0);
  });

  it("keeps the shipped length where nothing is set", () => {
    expect(cssMs("", 110)).toBe(110);
  });
});
