import { describe, expect, it } from "vitest";
import { confirmsRight, familyFor } from "./padPrefs";

describe("which face button confirms", () => {
  it("is the right one on Nintendo controllers when left to itself", () => {
    expect(confirmsRight("auto", "nintendo")).toBe(true);
    expect(confirmsRight("auto", "xbox")).toBe(false);
    expect(confirmsRight("bottom", "nintendo")).toBe(false);
    expect(confirmsRight("right", "playstation")).toBe(true);
  });

  it("takes the labels the user picked as the controller they have", () => {
    expect(familyFor("auto", "xbox")).toBe("xbox");
    expect(familyFor("nintendo", "xbox")).toBe("nintendo");
    expect(confirmsRight("auto", familyFor("nintendo", "steam"))).toBe(true);
  });
});
