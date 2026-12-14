/**
 * Where a control's fill pours in from and drains out to.
 *
 * Under the pointer or the focus a control fills the way a liquid would
 * (`console.css`, "how controls move"): a disc of the lighter fill comes in by
 * the edge the pointer crossed, or from the side the focus came from, spreads
 * until it covers the control, and drains back out by the edge it was left
 * by. Moving with the arrows, the focus reads as one liquid running from
 * button to button.
 *
 * This only says where: the disc's centre and how wide it must grow to cover
 * the control from there, as `--wet-x`, `--wet-y` and `--wet-d`. The CSS moves
 * it, with `transform` alone. The centre is never animated, so setting it in
 * the same frame as the hover or the focus starts is safe.
 */

/** What fills by spreading. Round icon buttons fill from their middle instead,
 *  and need nothing from here. */
const LIQUID = ":is(.cx-btn, .cx-pill, .cx-chip, .cx-setitem, .cx-tab)";

/** As long as the fill takes to cover the control (`console.css`). Left
 *  sooner, it drains back where it came in: moving the half-grown disc to the
 *  new edge would jump. */
const FILL_MS = 550;

const wetSince = new WeakMap<HTMLElement, number>();

function liquidOf(target: EventTarget | null): HTMLElement | null {
  return target instanceof Element ? target.closest<HTMLElement>(LIQUID) : null;
}

function centreOf(el: Element): [number, number] {
  const r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
}

/** Past the farthest corner by this much, so the disc has covered it while
 *  still moving and not in the curve's slow tail, a dark sliver closing late. */
const OVERREACH = 1.15;

/** The disc's centre at the point of `el` nearest to (x, y), a point in the
 *  window, and wide enough to reach its farthest corner from there. */
function aim(el: HTMLElement, x: number, y: number): void {
  const r = el.getBoundingClientRect();
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  if (!r.width || !r.height || !w || !h) return;
  // The control may stand scaled (hovered, pressed): back to its own size.
  const lx = Math.min(Math.max(0, ((x - r.left) * w) / r.width), w);
  const ly = Math.min(Math.max(0, ((y - r.top) * h) / r.height), h);
  const reach = Math.hypot(Math.max(lx, w - lx), Math.max(ly, h - ly));
  el.style.setProperty("--wet-x", `${lx.toFixed(1)}px`);
  el.style.setProperty("--wet-y", `${ly.toFixed(1)}px`);
  el.style.setProperty("--wet-d", `${Math.ceil(reach * 2 * OVERREACH) + 2}px`);
}

/** `wet`: already full for the other reason (hovered and focused at once), so
 *  the disc stays where it is. */
function pour(el: HTMLElement, x: number, y: number, wet: boolean): void {
  if (wet) return;
  aim(el, x, y);
  wetSince.set(el, performance.now());
}

function drain(el: HTMLElement, x: number, y: number, wet: boolean): void {
  if (wet) return;
  const since = wetSince.get(el);
  if (since === undefined || performance.now() - since >= FILL_MS) aim(el, x, y);
}

const focused = (el: HTMLElement) => el.hasAttribute("data-nav-focus");
const hovered = (el: HTMLElement) => el.matches(":hover");

// ---- pointer

function onOver(e: PointerEvent): void {
  const el = liquidOf(e.target);
  if (!el) return;
  // From one of its own children to another: it never left.
  if (e.relatedTarget instanceof Node && el.contains(e.relatedTarget)) return;
  pour(el, e.clientX, e.clientY, focused(el));
}

function onOut(e: PointerEvent): void {
  const el = liquidOf(e.target);
  if (!el) return;
  if (e.relatedTarget instanceof Node && el.contains(e.relatedTarget)) return;
  drain(el, e.clientX, e.clientY, focused(el));
}

// ---- focus
// The mark (`data-nav-focus`) goes on in `spatialNav.ts` right after the
// focus moves, so these run first and the disc already stands at its edge.

function onFocusIn(e: FocusEvent): void {
  const el = liquidOf(e.target);
  if (!el) return;
  const from = e.relatedTarget instanceof Element ? e.relatedTarget : el;
  const [x, y] = centreOf(from);
  pour(el, x, y, hovered(el));
}

function onFocusOut(e: FocusEvent): void {
  const el = liquidOf(e.target);
  // No new focus: the window lost it, and the mark stays.
  if (!el || !(e.relatedTarget instanceof Element)) return;
  const [x, y] = centreOf(e.relatedTarget);
  drain(el, x, y, hovered(el));
}

let wired = false;

/** Wire it once, at boot. The guard keeps HMR from stacking listeners. */
export function installLiquid(): void {
  if (wired) return;
  wired = true;
  document.addEventListener("pointerover", onOver, { passive: true });
  document.addEventListener("pointerout", onOut, { passive: true });
  document.addEventListener("focusin", onFocusIn);
  document.addEventListener("focusout", onFocusOut);
}
