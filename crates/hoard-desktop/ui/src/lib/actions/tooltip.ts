/**
 * One tooltip for the whole window: what a control does, shown under the
 * pointer after a short wait, or under the focus when it moves by keys or pad.
 *
 * It reads `data-tip`, never `title`. The engine's own tooltip comes late, in
 * the system's look, and never for the pad, and the app felt unexplained with
 * it (Dec 2026). So the source writes `data-tip` where it used to write
 * `title`, and this draws it. `data-tip-mouse` keeps a tip for the pointer
 * only: "drag it to move it" says nothing to the arrows.
 *
 * A row can carry a tip of its own (`data-tip` on the `.cx-row`), said by
 * whichever of its controls is pointed at or focused, never over the row's
 * words. It adds to what the row already writes under its title: a tip that
 * repeated that line was asked away (Dec 2026), so the source writes what is
 * not on screen: where else it is set, what it is out of the box, what
 * happens after.
 *
 * One element under `<body>`, reused. It moves with `transform` and fades with
 * `opacity`, nothing else: on Linux, WebKitGTK paints every frame on the CPU.
 *
 * A tip that came with the focus stays with it. Moving by keys scrolls the
 * page to centre the control, and the engine then fakes a pointer move under
 * a mouse that never moved: both used to close the tip, so by keyboard it
 * only showed on controls already in the middle (Dec 2026).
 */
import { byKeys } from "./spatialNav";

/** The first tip waits this long, so a pointer crossing the window shows none. */
const WAIT_MS = 450;
/** Within this long of a tip closing, the next one shows at once: reading
 *  along a row of icons should not wait at each. */
const WARM_MS = 500;
/** Room between the control and the tip, and the tip and the window's edge. */
const GAP = 8;

let tip: HTMLDivElement | null = null;
let anchor: HTMLElement | null = null;
/** What brought the current tip: the pointer, or the focus moving by keys. */
let via: "pointer" | "focus" = "pointer";
/** Where the pointer last really was. A pointer event at the same spot is the
 *  engine's own, after a scroll, not the hand on the mouse. */
let px = Number.NaN;
let py = Number.NaN;
let follow = 0;
/** The focus's tip has been shown: it may be hidden while its control is
 *  scrolled out of the page, and comes back with it. */
let placed = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let hiddenAt = 0;
// The control just pressed shows no tip until the pointer leaves it: the
// press is the answer to what it does.
let pressed: HTMLElement | null = null;

/** What the pointer and the keys can work. */
const CONTROL =
  "button, a[href], input, select, textarea, [role='switch'], [role='button'], [role='tab'], [tabindex]:not([tabindex='-1'])";

/** The tip of the row `control` sits in, if the row has one. */
function rowTip(control: Element): string {
  return control.closest<HTMLElement>(".cx-row")?.dataset.tip ?? "";
}

function textOf(el: HTMLElement): string {
  return el.dataset.tip || rowTip(el);
}

function tipOf(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) return null;
  const own = target.closest<HTMLElement>("[data-tip]");
  const tipped = own?.dataset.tip ? own : null;
  // A row's tip only through a control of it, and shown at that control.
  if (tipped?.classList.contains("cx-row")) {
    const control = target.closest<HTMLElement>(CONTROL);
    return control && tipped.contains(control) ? control : null;
  }
  return tipped;
}

function element(): HTMLDivElement {
  if (tip) return tip;
  tip = document.createElement("div");
  tip.className = "cx-tip";
  tip.id = "cx-tip";
  tip.setAttribute("role", "tooltip");
  document.body.append(tip);
  return tip;
}

function place(el: HTMLElement): void {
  const box = element();
  const text = textOf(el);
  if (!text) return;
  box.textContent = text;
  // Measured where it stands, still transparent, then moved into place.
  const r = el.getBoundingClientRect();
  placed = true;
  // Scrolled out under the bars, the tip was left over them on its own.
  const page = el.closest(".scroll")?.getBoundingClientRect();
  if (page && (r.bottom <= page.top || r.top >= page.bottom)) {
    box.classList.remove("on");
    return;
  }
  const w = box.offsetWidth;
  const h = box.offsetHeight;
  const x = Math.min(Math.max(GAP, r.left + r.width / 2 - w / 2), window.innerWidth - w - GAP);
  // At the end of a tall row the control sits half way down, and a tip right
  // over it covered the row's own words: it goes over the row.
  const row = el.closest(".cx-row > .rc")?.parentElement?.getBoundingClientRect();
  const top = row && r.top - row.top > h / 2 ? row.top : r.top;
  let y = top - h - GAP;
  if (y < GAP) y = r.bottom + GAP;
  box.style.transform = `translate3d(${Math.round(x)}px, ${Math.round(y)}px, 0)`;
  box.classList.add("on");
  // A control already described by something of its own keeps that.
  if (!el.hasAttribute("aria-describedby")) el.setAttribute("aria-describedby", "cx-tip");
}

function show(el: HTMLElement, from: "pointer" | "focus"): void {
  if (anchor === el) return;
  hide();
  anchor = el;
  via = from;
  const wait = performance.now() - hiddenAt < WARM_MS ? 0 : WAIT_MS;
  timer = setTimeout(() => {
    if (anchor === el && el.isConnected) place(el);
  }, wait);
}

function hide(): void {
  clearTimeout(timer);
  placed = false;
  if (tip?.classList.contains("on")) {
    tip.classList.remove("on");
    hiddenAt = performance.now();
  }
  if (anchor?.getAttribute("aria-describedby") === "cx-tip") anchor.removeAttribute("aria-describedby");
  anchor = null;
}

/** Whether this pointer event is the hand on the mouse, and not the engine
 *  re-reading what lies under a pointer that stayed put. */
function moved(e: PointerEvent): boolean {
  const real = e.clientX !== px || e.clientY !== py;
  px = e.clientX;
  py = e.clientY;
  return real;
}

function onMove(e: PointerEvent): void {
  moved(e);
}

function onOver(e: PointerEvent): void {
  if (e.pointerType === "touch") return;
  // The keys' tip stays until the pointer is really moved.
  const real = moved(e);
  if (via === "focus" && anchor && !real) return;
  const el = tipOf(e.target);
  if (el === pressed) return;
  if (el) show(el, "pointer");
  else hide();
}

function onOut(e: PointerEvent): void {
  if (via === "focus") return;
  const into = e.relatedTarget instanceof Node ? e.relatedTarget : null;
  if (pressed && !(into && pressed.contains(into))) pressed = null;
  if (anchor && !(into && anchor.contains(into))) hide();
}

function onDown(e: PointerEvent): void {
  pressed = tipOf(e.target);
  hide();
}

function onFocus(e: FocusEvent): void {
  // Only for the keys and the pad: a click focuses too, and that one is
  // already the pointer's business.
  if (!byKeys()) return;
  const el = tipOf(e.target);
  // A row's can be for the mouse alone too, unless the control has its own.
  const mouseOnly =
    el?.hasAttribute("data-tip-mouse") || (!el?.dataset.tip && el?.closest(".cx-row")?.hasAttribute("data-tip-mouse"));
  if (el && !mouseOnly) show(el, "focus");
  else hide();
}

/** The page moved under the tip. The pointer's tip goes, it points at
 *  something else now; the focus's follows its control, once a frame. */
function onScroll(): void {
  if (via !== "focus" || !anchor) {
    hide();
    return;
  }
  if (!placed || follow) return;
  follow = requestAnimationFrame(() => {
    follow = 0;
    if (anchor?.isConnected && via === "focus") place(anchor);
  });
}

function onBlur(e: FocusEvent): void {
  if (anchor && e.target instanceof Node && anchor.contains(e.target)) hide();
}

function onKey(e: KeyboardEvent): void {
  if (e.key === "Escape") hide();
}

let wired = false;

/** Wire it once, at boot. The guard keeps HMR from stacking listeners. */
export function installTooltips(): void {
  if (wired) return;
  wired = true;
  document.addEventListener("pointermove", onMove, { passive: true });
  document.addEventListener("pointerover", onOver, { passive: true });
  document.addEventListener("pointerout", onOut, { passive: true });
  document.addEventListener("pointerdown", onDown, { passive: true, capture: true });
  document.addEventListener("focusin", onFocus);
  document.addEventListener("focusout", onBlur);
  document.addEventListener("keydown", onKey, true);
  // Anything that moves the page under a tip leaves it pointing at nothing.
  document.addEventListener("scroll", onScroll, { passive: true, capture: true });
  window.addEventListener("wheel", hide, { passive: true });
  window.addEventListener("blur", hide);
  window.addEventListener("hashchange", hide);
}
