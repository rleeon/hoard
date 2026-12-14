/**
 * A switch's knob stretching as it runs across.
 *
 * When a switch (`.cx-sw`) flips, its knob slides over on its own CSS
 * transition (`console.css`, "the knob, a drop"). This adds the stretch: the
 * knob grows into an oval on the way and draws back into a disc as it lands,
 * the way a drop of liquid runs. A transition cannot do it, since the knob is
 * the same disc at both ends and a transition between two equal values does
 * nothing.
 *
 * The stretch is added on top of what the knob is already doing
 * (`composite: "add"`), not put in its place: pressed again half way through,
 * the second stretch adds to what is left of the first instead of cutting it
 * back to a disc, which read as the knob jumping.
 *
 * Any flip plays it, by the pointer, a key, the pad or the page showing
 * another game, since the knob slides in all of them. A switch drawn for the
 * first time has no old value and does not.
 */

const STRETCH: Keyframe[] = [
  { transform: "scale(1, 1)", easing: "cubic-bezier(0.4, 0, 0.6, 1)" },
  { transform: "scale(1.4, 0.86)", offset: 0.47, easing: "cubic-bezier(0.4, 0, 0.6, 1)" },
  { transform: "scale(1, 1)" },
];

/** A little longer than the slide (0.5 s), so the knob is round again only
 *  once it has stopped. The widest point is where it runs fastest, half way. */
const STRETCH_MS = 560;

let wired = false;

export function installKnobs(): void {
  if (wired) return;
  wired = true;
  new MutationObserver((records) => {
    // The debug panel's switch that turns motion off says so to the CSS; this
    // has to ask. Asking for less motion from the system does not stop it: the
    // controls keep theirs (`app.css`, "Motion").
    if (document.documentElement.classList.contains("perf-no-motion")) return;
    for (const r of records) {
      const el = r.target;
      if (!(el instanceof HTMLElement) || !el.classList.contains("cx-sw")) continue;
      if (r.oldValue === null || r.oldValue === el.getAttribute("aria-checked")) continue;
      el.animate(STRETCH, { duration: STRETCH_MS, pseudoElement: "::after", composite: "add" });
    }
  }).observe(document.documentElement, {
    subtree: true,
    attributes: true,
    attributeFilter: ["aria-checked"],
    attributeOldValue: true,
  });
}
