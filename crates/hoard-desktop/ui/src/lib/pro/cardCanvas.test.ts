import { describe, expect, it } from "vitest";
import { cardSize, cssRgb, factColumns, gemColour, vividColour, type Oklch } from "./cardCanvas";

/** A small picture: so many pixels of each colour, as canvas pixels. */
const picture = (...parts: [number, number, number, number][]) =>
  parts.flatMap(([count, r, g, b]) => Array.from({ length: count }, () => [r, g, b, 255]).flat());

const luminance = (css: string) => {
  const [r, g, b] = css
    .match(/\d+/g)!
    .map((v) => Number(v) / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

describe("vividColour", () => {
  it("takes the cover's strongest colour, not the brown of its average", () => {
    // Mostly black, some dull wood, a good patch of yellow.
    const [, , hue] = vividColour(picture([600, 8, 8, 10], [300, 92, 74, 60], [200, 250, 235, 0]));
    expect(hue).toBeGreaterThan(95);
    expect(hue).toBeLessThan(115);
  });

  it("averages red as red, on both sides of the turn", () => {
    const [, , hue] = vividColour(picture([100, 230, 20, 60], [100, 220, 20, 90]));
    expect(hue > 350 || hue < 25).toBe(true);
  });

  it("calls a black and white cover grey, coloured specks and all", () => {
    expect(vividColour(picture([990, 128, 128, 128], [5, 255, 0, 0]))[1]).toBeLessThan(0.03);
    expect(vividColour([])[1]).toBeLessThan(0.03);
  });
});

it("writes sizes whole, rounded down, in GB from the first one on", () => {
  const GB = 1024 ** 3;
  expect(cardSize(279.9 * GB)).toBe("279 GB");
  expect(cardSize(99999 * GB)).toBe("99999 GB");
  expect(cardSize(GB - 1)).toBe("1023 MB");
  expect([cardSize(0), cardSize(1500)]).toEqual(["0 B", "1 kB"]);
});

it("spreads the facts evenly, and by their widths once one needs more", () => {
  expect(factColumns([60, 40, 40, 100], 640)).toEqual([0, 160, 320, 480]);
  // The gaps come out equal and the last column ends where the rule does.
  expect(factColumns([60, 40, 40, 200], 640)).toEqual([0, 160, 300, 440]);
});

it("reads in dark ink whatever the colour", () => {
  const ink = ([, , h]: Oklch) => cssRgb([0.17, 0.035, h]);
  for (let hue = 0; hue < 360; hue += 10) {
    const rgb = cssRgb([0.55, 0.2, hue]).match(/\d+/g)!.map(Number) as [number, number, number];
    for (const colour of [vividColour(picture([100, ...rgb])), gemColour(hue)]) {
      expect(contrast(cssRgb(colour), ink(colour))).toBeGreaterThan(4.5);
    }
  }
});
