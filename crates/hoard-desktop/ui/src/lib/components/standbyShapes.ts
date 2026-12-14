/**
 * The "please stand by" test card as data, so the cover draws it as SVG
 * (`StandBy.svelte`, `TestPattern.svelte`) and the page of a game with no art
 * paints the same lines once onto a canvas (`console/standbyStage.ts`).
 * Coordinates are in a 200 x 200 box for the middle and 60 x 60 for a corner
 * target. A shape with a `width` is stroked, round-capped; one without is filled.
 */
export type Shape = { d: string; width?: number; alpha: number };

const C = 100;
export const polar = (r: number, deg: number) => {
  const a = (deg * Math.PI) / 180;
  return { x: C + r * Math.cos(a), y: C + r * Math.sin(a) };
};
const circle = (cx: number, cy: number, r: number) =>
  `M${cx - r} ${cy}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
// A filled pie slice of the inner circle, the shaded wedges of the original.
const wedge = (r: number, from: number, to: number) => {
  const a = polar(r, from);
  const b = polar(r, to);
  return `M${C} ${C}L${a.x} ${a.y}A${r} ${r} 0 0 1 ${b.x} ${b.y}Z`;
};
// The funnel under the inner circle, narrowing towards the bottom of the ring.
const ladder = [52, 42, 33, 25, 18, 12, 7].map((w, i) => `M${C - w} ${142 + i * 6.2}H${C + w}`).join("");

/** The big ring, its X, the inner circle with its wedges, the ladder. */
export const MIDDLE: Shape[] = [
  { d: "M100 8V136", width: 1.4, alpha: 0.7 },
  { d: "M37 37 72 72M163 37 128 72M37 163 72 128M163 163 128 128", width: 1.6, alpha: 0.75 },
  { d: circle(C, C, 93), width: 2.4, alpha: 0.85 },
  { d: wedge(40, 205, 240), alpha: 0.55 },
  { d: wedge(40, 25, 60), alpha: 0.55 },
  { d: "M97 62 103 62 106 140 94 140Z", alpha: 0.35 },
  { d: circle(C, C, 40), width: 2, alpha: 0.85 },
  { d: ladder, width: 2, alpha: 0.7 },
];

export const CORNER: Shape[] = [
  { d: circle(30, 30, 27), width: 1.8, alpha: 0.75 },
  { d: circle(30, 30, 20), width: 0.9, alpha: 0.45 },
  { d: "M30 3V57M3 30H57", width: 0.9, alpha: 0.45 },
  { d: "M30 30 18 10H42ZM30 30 18 50H42Z", alpha: 0.28 },
];

/** The numbers either side of the inner circle, 2 to 5 and back. */
export const NUMBERS = ["2", "3", "4", "5"].flatMap((n, i) =>
  [polar(30, -68 + i * 11), polar(30, 112 + i * 11)].map((p) => ({ n, ...p })),
);
export const NUMBER_FONT = { size: 6.5, weight: 700, alpha: 0.6 };

// Condensed to `width`: the font has no narrow cut, and the original's
// lettering is tall and tight.
export const WORDS = { text: "PLEASE STAND BY", x: 100, y: 107.8, width: 174, size: 22, weight: 800, alpha: 0.92 };
