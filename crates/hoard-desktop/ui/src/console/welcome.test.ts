import { describe, expect, it } from "vitest";
import { inSeason, WALL, welcomePages } from "./welcome";

describe("welcomePages", () => {
  it("shows every page to a Hoard One account the first time", () => {
    expect(welcomePages({ seen: false, cloud: true, told: false })).toEqual([
      "thanks",
      "news",
      "models",
      "diagnostics",
    ]);
  });

  it("says nothing of diagnostics to a server of one's own, which never gets them", () => {
    expect(welcomePages({ seen: false, cloud: false, told: false })).toEqual(["thanks", "news", "models"]);
    expect(welcomePages({ seen: true, cloud: false, told: false })).toEqual([]);
  });

  it("comes back with the diagnostics page when it was closed before reaching it", () => {
    expect(welcomePages({ seen: true, cloud: true, told: false })).toEqual(["models", "diagnostics"]);
    expect(welcomePages({ seen: true, cloud: true, told: true })).toEqual([]);
  });
});

describe("inSeason", () => {
  it("greets from December to Epiphany", () => {
    expect(inSeason(new Date(2026, 11, 24))).toBe(true);
    expect(inSeason(new Date(2027, 0, 6, 23, 59))).toBe(true);
    expect(inSeason(new Date(2027, 0, 7))).toBe(false);
    expect(inSeason(new Date(2026, 10, 30))).toBe(false);
  });
});

it("has a different game on every tile of the wall", () => {
  expect(new Set(WALL).size).toBe(21);
});
