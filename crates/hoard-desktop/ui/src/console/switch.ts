/**
 * How a new game comes on screen: what is there fades out, the next one is
 * drawn, and it fades in. The page (`collection/Collection.svelte`) and the
 * art behind it (`Stage.svelte`) do it together, so a new game reads as one
 * change instead of text jumping under a picture that cuts.
 *
 * The lengths are `--switch-out` and `--switch-in` in `console.css`, with
 * these as their fallbacks; the debug panel can set them on the root. Read
 * here only to know when the fade out is over. Opacity alone: the one thing
 * WebKitGTK animates for free, and a fade is what less motion asks for in
 * place of movement, so the global flattening leaves it alone.
 */

/** The fade out, in ms: short, the next game is what was asked for. */
export const SWITCH_OUT_MS = 110;
/** The fade in, in ms. */
export const SWITCH_IN_MS = 240;

/** The fade out's length now, in ms. */
export function switchOutMs(): number {
  const set = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--switch-out"));
  return Number.isFinite(set) ? set : SWITCH_OUT_MS;
}
