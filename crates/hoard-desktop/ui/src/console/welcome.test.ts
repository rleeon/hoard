import { describe, expect, it } from "vitest";
import { inSeason, WALL, welcomePages, welcomeRead, welcomeStart } from "./welcome";

describe("the welcome window", () => {
  it("says nothing of diagnostics to a server of one's own, which never gets them", () => {
    expect(welcomePages(true)).toEqual(["thanks", "news", "models", "diagnostics"]);
    expect(welcomePages(false)).toEqual(["thanks", "news", "models"]);
  });

  it("opens on the thanks until it has been read, and then never by itself", () => {
    expect(welcomeStart({ seen: false, cloud: true, told: false })).toBe(0);
    expect(welcomeStart({ seen: false, cloud: false, told: false })).toBe(0);
    expect(welcomeStart({ seen: true, cloud: true, told: true })).toBeNull();
    expect(welcomeStart({ seen: true, cloud: false, told: false })).toBeNull();
  });

  it("is not read when it was closed before the diagnostics page", () => {
    expect(welcomeRead({ cloud: true, told: false })).toBe(false);
    expect(welcomeRead({ cloud: true, told: true })).toBe(true);
    expect(welcomeRead({ cloud: false, told: false })).toBe(true);
  });

  it("opens on the models for whoever signs in to Hoard One after reading it without", () => {
    const at = welcomeStart({ seen: true, cloud: true, told: false });
    expect(welcomePages(true)[at!]).toBe("models");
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
