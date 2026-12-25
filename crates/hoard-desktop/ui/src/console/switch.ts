/**
 * How a new game comes on screen: what is there fades out, the next one is
 * drawn, and it fades in. The page (`collection/Collection.svelte`) and the
 * art behind it (`Stage.svelte`) do it together, so a new game reads as one
 * change instead of text jumping under a picture that cuts.
 *
 * The lengths are `--switch-wait`, `--switch-out` and `--switch-in` in
 * `console.css`, with these as their fallbacks: set for a page painted without a
 * GPU, or from the debug panel. Read here only to know when the fade out is
 * over. Opacity alone: the one thing WebKitGTK animates for free, and a fade is
 * what less motion asks for in place of movement, so the global flattening
 * leaves it alone.
 */

/** How long what is there stays before it fades, in ms. */
export const SWITCH_WAIT_MS = 0;
/** The fade out, in ms: short, the next game is what was asked for. */
export const SWITCH_OUT_MS = 110;
/** The fade in, in ms. */
export const SWITCH_IN_MS = 240;

/** A CSS time in ms, or `shipped` where nothing is set. The minifier writes
 *  `180ms` as `.18s`, so the unit counts. */
export function cssMs(value: string, shipped: number): number {
  const set = parseFloat(value);
  if (!Number.isFinite(set)) return shipped;
  return /\ds\s*$/.test(value) ? set * 1000 : set;
}

/** From a new game being chosen to the old one being gone, in ms. */
export function switchOutMs(): number {
  const root = getComputedStyle(document.documentElement);
  const now = (name: string, shipped: number) => cssMs(root.getPropertyValue(name), shipped);
  return now("--switch-wait", SWITCH_WAIT_MS) + now("--switch-out", SWITCH_OUT_MS);
}
