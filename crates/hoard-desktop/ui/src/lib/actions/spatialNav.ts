/**
 * Arrow keys move the focus between controls, and Enter presses them. Steam's
 * desktop layout sends the Deck's d-pad as arrows and its face button as Enter,
 * so this is what lets the app be driven without the trackpad; it is also how
 * to try that from a PC keyboard.
 *
 * Up and Down go line by line, the way the page reads, inside the area the
 * focus is in (the sidebar, the page, a dialog), and leave it only for an area
 * straight above or below. Measuring plain distance instead sent Down from a
 * page into the sidebar's buttons whenever those happened to be closer. Left
 * and Right stay on the line and cross into the area beside it. Ctrl+Up/Down
 * scroll the page and leave the focus where it is.
 *
 * A container marked `data-nav-layer` is a single stop seen from outside. Enter
 * goes into it, and from then on the arrows stay among what it holds until
 * Escape (B on the Deck), or an arrow past its edge, brings the focus back up
 * onto it. Layers nest: on the
 * Panel the games are one, and each game is one inside it. The title bar is
 * one too, so going up never lands straight on its star or its close button. A page marked
 * `data-nav-page` is left, at any edge or with Escape, for its own entry in the
 * sidebar, and Enter on that entry goes back in. A page with no entry (a game's
 * history) has its way back marked `data-nav-back`, and Escape lands there.
 * Enter that opens another page lands on that page's start.
 *
 * A dialog opened from the keys takes the arrows in at once, on its way out
 * (the first button of its footer, «Cancelar») whenever it has a dangerous
 * button (`data-nav-danger`, red when it is the one under the arrows), so an
 * Enter too many never deletes anything. Closing it brings them back to what
 * opened it. Tab goes round inside it for as long as it is open (`tabInside`).
 * A panel that drops over the page (`navPopup`: the bell, the eye)
 * does the same, never starting on its dangerous one either (the bell's
 * «Borrar todo»), and Escape closes it.
 *
 * What hangs from the bar (`data-nav-hang`: the eye, the bell, the languages)
 * is left with an arrow past its edge too, sideways on to the button beside
 * the one that opened it, as a row of menus is. With nothing to press inside,
 * any arrow leaves it.
 *
 * Q and E (L1 and R1 on a controller, `gamepad.ts`) go to the previous and
 * next page of the sidebar. Ctrl+Z (the top face button) takes back the last
 * Escape (`navUndo.ts`).
 *
 * `navMarked` says what the arrows are on, and `navActions` what Enter and
 * Escape do from there, for the hint at the bottom of the window.
 *
 * Where the geometry gets it wrong, a control names the next one itself:
 * `data-nav-down="rename"` goes to the control with `data-nav-id="rename"`
 * (several ids, the first one on screen). The buttons drawn over a cover all
 * sit inside the cover's own box, which no measuring sorts out.
 *
 * A container of same-sized stops in rows (the covers) is marked
 * `data-nav-even`: an arrow inside it only looks at the rows around.
 *
 * It only takes an arrow nobody else wanted: a component with arrows of its own
 * (an open `Select`, a slider) calls `preventDefault` first. Inside a text field
 * Left and Right move the caret until it reaches either end of the text.
 */

import { writable } from "svelte/store";
import { forgetUndo, keepTyped, offerUndo, openerOf, rememberOpener, undoBack, undoOffers, watchPresses } from "./navUndo";

const LAYER = "[data-nav-layer]";

const FOCUSABLE = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
  "[contenteditable='true']",
  // Something that is not a control but is still a place to land on.
  "[data-nav-stop]",
  LAYER,
].join(",");

/** Where the arrows are shut in while it is open: a dialog, or a panel over
 *  the page. Not while it fades out (Svelte makes it inert then). */
const DIALOG = '[role="dialog"][aria-modal="true"]:not([inert]), [data-nav-popup]:not([inert])';
const IN_DIALOG = '[role="dialog"], [data-nav-popup]';

const REGION =
  '[role="dialog"][aria-modal="true"], [data-nav-popup], aside, main, [data-nav-page], [data-nav-region]';

const TEXT_INPUTS = new Set(["text", "search", "url", "tel", "email", "password", "number"]);

/** Roles a keyboard expects Enter to press, which only native controls do alone. */
const PRESSABLE = new Set(["button", "link", "checkbox", "switch", "tab", "menuitem"]);

type Dir = "up" | "down" | "left" | "right";
type Box = { el: HTMLElement; r: DOMRect };

const DIRS: Record<string, Dir> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
};

let lastEl: HTMLElement | null = null;
/** The control the arrows are still on while they scroll the page past it. */
let reading: HTMLElement | null = null;
let lastRect: DOMRect | null = null;
let marked: Element | null = null;
/** The last control focused outside any dialog: where the focus goes back to
 *  when the dialog closes, not to whatever was under its buttons. */
let outside: HTMLElement | null = null;
let keys = false;
/** When the arrows last moved the focus: a card is still gliding into view for
 *  a moment after, and is not "scrolled out of sight" while it does. */
let movedAt = 0;
/** The route `lastEl` was on: when it changed, the old place is gone. */
let lastRoute = "";
/** The page this one was opened from (`to`), and the card the focus was in
 *  there, by its `data-nav-key`. */
let cameFrom: { route: string; to: string; key: string | null } | null = null;
/** The card under the pointer's last press, and the route it was on. A click
 *  need not focus what it pressed, and the focus can still be on another card
 *  the arrows left it on. */
let pressed: { route: string; key: string | null } | null = null;
/** What each layer last held the focus on, one level down. */
const remembered = new WeakMap<Element, HTMLElement>();
/** Where the arrows last were on each page in layers, at its own level. */
const lastOnPage = new WeakMap<Element, HTMLElement>();
/** Where the focus last was in each zone, at the zone's own level. */
const zoneLast = new WeakMap<Element, HTMLElement>();

/** A zone is a region, or several marked as one with `data-nav-zone`: the top
 *  bar's tabs, list controls and buttons are one bar to the eye. */
function zoneOf(el: Element): Element {
  return el.closest("[data-nav-zone]") ?? regionOf(el);
}

/**
 * Into `zone` from another one, the console way: the arrow's direction only
 * says which zone, and the focus lands back where it last was there, else on
 * what the zone marks as its start (the chosen game), else on its first on
 * screen. By distance alone, Up from a game's page landed on whatever sat
 * nearest above (the filter's little arrow), and Up from the dock on a cover.
 */
function landingIn(zone: Element, pool: HTMLElement[], from?: DOMRect, dir?: Dir): HTMLElement | null {
  const all = pool.filter((el) => zoneOf(el) === zone);
  // Never onto a dangerous one (the window's close button): the arrow only
  // chose the zone, and the next press would do it.
  const safe = all.filter((el) => !el.matches("[data-nav-danger]"));
  const inZone = safe.length > 0 ? safe : all;
  const last = zoneLast.get(zone);
  if (last && inZone.includes(last)) return last;
  // Where you are (the open section's tab), then what the zone starts on.
  for (const sel of ['[aria-current="page"]', "[data-nav-start]"]) {
    const start = zone.querySelector(sel);
    const marked = start && inZone.find((el) => start.contains(el));
    if (marked) return marked;
  }
  // Never there: the one nearest the way the arrow went.
  if (from && dir) {
    const boxes = inZone.map((el) => ({ el, r: rectOf(el) }));
    const near = dir === "left" || dir === "right" ? horizontal(from, dir, boxes) : vertical(from, dir, boxes);
    if (near) return near;
  }
  return firstOnScreen(inZone);
}

/**
 * One arrow, the console way. Inside the zone it moves by distance, sideways
 * along its own line.
 * At the zone's edge the arrow only chooses the next zone: one across its path
 * first (level with it going sideways, over or under it going up or down), as
 * a console's projection does; else one at most 45 degrees off (the dock,
 * floating apart). Then it lands where the focus last was in that zone.
 * By distance alone, Right from the last cover of a row went up to the top
 * bar, nearer than the game's buttons lower down.
 */
function zoneStep(from: DOMRect, dir: Dir, origin: HTMLElement, pool: HTMLElement[]): HTMLElement | null {
  const own = zoneOf(origin);
  const boxes = pool.filter((el) => el !== origin).map((el) => ({ el, r: rectOf(el) }));
  const inside = boxes.filter((b) => zoneOf(b.el) === own);
  const sideways = dir === "left" || dir === "right";
  // Sideways only along our own line: Left from a button alone on its line
  // is the way out to the covers, not up to the line above.
  const level = inside.filter(({ r }) => r.top < from.bottom && r.bottom > from.top);
  const near = sideways ? horizontal(from, dir, level) : vertical(from, dir, inside);
  if (near) return near;
  const along = (r: DOMRect) =>
    dir === "right" ? r.left - from.right : dir === "left" ? from.left - r.right : dir === "down" ? r.top - from.bottom : from.top - r.bottom;
  const off = (r: DOMRect) =>
    sideways
      ? Math.max(0, r.top - from.bottom, from.top - r.bottom)
      : Math.max(0, r.left - from.right, from.left - r.right);
  // Another zone is entered by what of it is on screen: Down from the dock, at
  // the bottom, went to covers scrolled out of sight below it.
  const seen = (r: DOMRect) => r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
  const zones = new Map<Element, Box[]>();
  for (const b of boxes) {
    const z = zoneOf(b.el);
    if (z === own || z === document.body || along(b.r) < -4 || !seen(b.r)) continue;
    zones.set(z, [...(zones.get(z) ?? []), b]);
  }
  let best: Element | null = null;
  let bestScore = Infinity;
  for (const [z, zb] of zones) {
    const zr = z.getBoundingClientRect();
    const across = sideways ? zr.top < from.bottom && zr.bottom > from.top : zr.left < from.right && zr.right > from.left;
    const gap = Math.min(...zb.map((b) => Math.max(0, along(b.r))));
    const tilt = Math.min(...zb.map((b) => off(b.r) - Math.max(0, along(b.r))));
    if (!across && tilt > 0) continue;
    // Standing beside ours is not over or under it: Down from a game's tabs
    // went to the covers, and that opened another game.
    if (!sideways && !across && beside(zr, own.getBoundingClientRect())) continue;
    // Nor is one that passes over us beside us: Right from the last button of
    // Statistics went up to the bar along the top, and the dock, to the right
    // and a little lower, could not be reached at all.
    if (sideways && !across && zr.left < from.right && zr.right > from.left) continue;
    const score = (across ? 0 : 1e6) + gap;
    if (score < bestScore) {
      bestScore = score;
      best = z;
    }
  }
  return best && landingIn(best, pool, from, dir);
}

/** In an even grid (`data-nav-even`), what one arrow can reach without leaving
 *  it: the rest of `el`'s row and the whole rows next to it. Measuring every
 *  control on the page took 28 ms a press with 400 covers. */
function nearRows(el: HTMLElement): HTMLElement[] {
  if (!el.parentElement?.hasAttribute("data-nav-even")) return [];
  const near: HTMLElement[] = [];
  for (const way of ["previousElementSibling", "nextElementSibling"] as const) {
    let top = el.offsetTop;
    let rows = 0;
    for (let next = el[way]; next instanceof HTMLElement; next = next[way] as Element | null) {
      if (!next.matches(FOCUSABLE)) continue;
      if (next.offsetTop !== top && ++rows > 1) break;
      top = next.offsetTop;
      near.push(next);
    }
  }
  return near;
}

/** Two areas side by side, for most of the height of both. */
function beside(a: DOMRect, b: DOMRect): boolean {
  const shared = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
  return shared > a.height / 2 && shared > b.height / 2;
}

/** Below the last control there can be more to read, with nothing to press in
 *  it (a game's Statistics): the page goes down first, and only at its end does
 *  the arrow leave it. Up comes back the same way. True when it scrolled. */
function readOn(el: HTMLElement, dir: Dir): boolean {
  const scroller = pageScroller(el);
  if (!scroller?.contains(el)) return false;
  const view = scroller.getBoundingClientRect();
  const more =
    dir === "down"
      ? scroller.scrollTop + scroller.clientHeight < scroller.scrollHeight - 8
      : reading === el && rectOf(el).top < view.top;
  reading = more ? el : null;
  if (more) scroller.scrollBy({ top: (dir === "down" ? 0.6 : -0.6) * scroller.clientHeight, behavior: "smooth" });
  return more;
}

function scope(): Element | Document {
  const dialogs = document.querySelectorAll<HTMLElement>(DIALOG);
  return dialogs[dialogs.length - 1] ?? document;
}

function regionOf(el: Element): Element {
  return el.closest(REGION) ?? document.body;
}

/** The layer `el` is inside, not counting `el` itself, nor a layer outside the
 *  open dialog. */
function layerOf(el: Element, root: Element | Document = document): Element | null {
  const layer = el.parentElement?.closest(LAYER) ?? null;
  return layer && root.contains(layer) ? layer : null;
}

function sidebarEntry(): HTMLElement | null {
  return document.querySelector<HTMLElement>('aside [aria-current="page"]');
}

function currentPage(): Element | null {
  return document.querySelector("main [data-nav-page]");
}

/** One level above a page's layers: its sidebar entry, or its own way back. */
function pageBack(): HTMLElement | null {
  return sidebarEntry() ?? currentPage()?.querySelector<HTMLElement>("[data-nav-back]") ?? null;
}

/** Where coming into a page in layers lands: back where the arrows last were
 *  on it, else its first stop under `data-nav-start` (the Panel's first game),
 *  else its top, never whichever is level with what the focus left behind. */
function startOf(page: Element, pool: HTMLElement[]): HTMLElement | null {
  const last = lastOnPage.get(page);
  if (last && pool.includes(last)) return last;
  const start = page.querySelector("[data-nav-start]");
  const first = start && firstOnScreen(pool.filter((el) => start.contains(el)));
  if (first) return first;
  const units = pool.filter((el) => page.contains(el)).map((el) => ({ el, r: rectOf(el) }));
  return closest(units, (r) => r.top + r.left * 0.01);
}

/** What the eye sees of a control. A switch is a 1 px checkbox drawn by the
 *  spans around it: its own outline is invisible, and its own box is in the
 *  wrong place to measure from. */
function visualOf(el: HTMLElement): HTMLElement {
  let node = el;
  while (node.parentElement) {
    const r = node.getBoundingClientRect();
    if (r.width >= 8 && r.height >= 8) break;
    node = node.parentElement;
  }
  return node;
}

function rectOf(el: HTMLElement): DOMRect {
  return visualOf(el).getBoundingClientRect();
}

/** The stops one level inside `layer` (the page itself when null): its own
 *  controls and the layers it holds, never what those layers hold. */
function candidates(root: Element | Document, layer: Element | null): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => {
    if (el.closest("[inert]")) return false;
    // Mouse-only controls: the way back to the game in the hints.
    if (el.closest("[data-nav-skip]")) return false;
    if (layerOf(el, root) !== layer) return false;
    if (!el.hasAttribute("data-nav-stop") && el.closest("[aria-hidden='true']")) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
  });
}

/** Whether the arrow belongs to the field itself: moving its caret, or its value. */
function fieldKeepsArrow(el: Element, dir: Dir): boolean {
  if (el instanceof HTMLElement && el.isContentEditable) return true;
  const horizontal = dir === "left" || dir === "right";
  if (el instanceof HTMLInputElement) {
    if (el.type === "range") return horizontal;
    if (!TEXT_INPUTS.has(el.type) || !horizontal) return false;
  } else if (!(el instanceof HTMLTextAreaElement)) {
    return false;
  }
  const { selectionStart: start, selectionEnd: end, value } = el;
  // `number` and `email` give no caret in WebKit: the arrow leaves.
  if (start === null || end === null) return false;
  if (start !== end) return true;
  switch (dir) {
    case "left":
      return start > 0;
    case "right":
      return end < value.length;
    case "up":
      return value.slice(0, start).includes("\n");
    case "down":
      return value.slice(end).includes("\n");
  }
}

/** What the engine does with a real Left or Right in a field: a slider's step,
 *  or the caret one place over. False where it cannot be done from here. */
function nudge(el: Element, dir: Dir): boolean {
  if (dir !== "left" && dir !== "right") return false;
  if (el instanceof HTMLInputElement && el.type === "range") {
    if (dir === "right") el.stepUp();
    else el.stepDown();
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  }
  if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return false;
  const { selectionStart: start, selectionEnd: end } = el;
  if (start === null || end === null) return false;
  const at = start !== end ? (dir === "left" ? start : end) : start + (dir === "left" ? -1 : 1);
  el.setSelectionRange(at, at);
  return true;
}

function closest(boxes: Box[], score: (r: DOMRect) => number): HTMLElement | null {
  let best: Box | null = null;
  let bestScore = Infinity;
  for (const b of boxes) {
    const s = score(b.r);
    if (s < bestScore) {
      bestScore = s;
      best = b;
    }
  }
  return best?.el ?? null;
}

/** The next line up or down, and on it the control nearest ours across. */
function vertical(from: DOMRect, dir: "up" | "down", boxes: Box[]): HTMLElement | null {
  const mid = from.top + from.height / 2;
  const ahead = boxes.filter(({ r }) => (dir === "down" ? r.top >= mid : r.bottom <= mid));
  if (ahead.length === 0) return null;
  let first = ahead[0];
  for (const b of ahead) {
    if (dir === "down" ? b.r.top < first.r.top : b.r.bottom > first.r.bottom) first = b;
  }
  const line = ahead.filter(({ r }) => r.top < first.r.bottom && r.bottom > first.r.top);
  const cx = from.left + from.width / 2;
  return closest(
    line,
    (r) => Math.max(0, r.left - from.right, from.left - r.right) + Math.abs(r.left + r.width / 2 - cx) * 0.01,
  );
}

/** Along the line first; only when nothing is level with us, the nearest that way. */
function horizontal(from: DOMRect, dir: "left" | "right", boxes: Box[]): HTMLElement | null {
  // Clear of our own box, so a full-width row in the sidebar has nothing to its
  // left, rather than everything above it.
  const side = boxes.filter(({ r }) => (dir === "right" ? r.left >= from.right - 4 : r.right <= from.left + 4));
  const gap = (r: DOMRect) => Math.max(0, dir === "right" ? r.left - from.right : from.left - r.right);
  const cy = from.top + from.height / 2;
  const drift = (r: DOMRect) => Math.abs(r.top + r.height / 2 - cy);
  const level = side.filter(({ r }) => r.top < from.bottom && r.bottom > from.top);
  if (level.length > 0) return closest(level, (r) => gap(r) + drift(r) * 0.01);
  return closest(
    side,
    (r) => gap(r) + Math.max(0, r.top - from.bottom, from.top - r.bottom) * 2 + drift(r) * 0.1,
  );
}

function pick(from: DOMRect, dir: Dir, region: Element, boxes: Box[], inLayer: boolean): HTMLElement | null {
  const paged = region.matches("[data-nav-page]");
  if (dir === "left" || dir === "right") {
    const next = horizontal(from, dir, boxes);
    return paged && next?.closest("aside") ? (sidebarEntry() ?? next) : next;
  }
  // Inside a layer, or outside every area (a notification floating over the
  // page): anything goes.
  if (inLayer || region === document.body) return vertical(from, dir, boxes);
  const own = vertical(from, dir, boxes.filter((b) => regionOf(b.el) === region));
  if (own) return own;
  if (paged) {
    const entry = sidebarEntry();
    if (entry) return entry;
  }
  // The end of this area: on into one straight above or below it (the title bar
  // over the page), never into one beside it.
  const rr = region.getBoundingClientRect();
  return vertical(
    from,
    dir,
    boxes.filter((b) => regionOf(b.el) !== region && b.r.left < rr.right && b.r.right > rr.left),
  );
}

/** Where `el` says this arrow goes, if that control is there. */
function linked(el: HTMLElement, dir: Dir, pool: HTMLElement[]): HTMLElement | null {
  for (const id of el.getAttribute(`data-nav-${dir}`)?.split(" ") ?? []) {
    const hit = pool.find((c) => c.dataset.navId === id);
    if (hit) return hit;
  }
  return null;
}

function inSight(pool: HTMLElement[]): HTMLElement[] {
  return pool.filter((el) => {
    const r = rectOf(el);
    return r.bottom > 0 && r.top < window.innerHeight;
  });
}

/** With nothing focused, the first arrow picks the top-left control on screen. */
function firstOnScreen(pool: HTMLElement[]): HTMLElement | null {
  const onScreen = inSight(pool);
  return closest(
    (onScreen.length > 0 ? onScreen : pool).map((el) => ({ el, r: rectOf(el) })),
    (r) => Math.max(0, r.top) + r.left * 0.5,
  );
}

/** Going into a layer: back to the layer it last held, when it holds layers
 *  (the game the user was on), otherwise the control it marks `data-nav-start`
 *  (the title bar's bell, not the star at its left edge), otherwise its first. */
function inside(layer: Element): HTMLElement | null {
  const pool = candidates(scope(), layer);
  const last = remembered.get(layer);
  if (last?.matches(LAYER) && pool.includes(last)) return last;
  // The first mark that holds a stop of this level: a layer inside can carry
  // its own (the Panel's pager, ahead of the first game).
  const start = [...layer.querySelectorAll("[data-nav-start]")].find((s) =>
    pool.some((el) => s.contains(el)),
  );
  const first = start && pool.find((el) => start.contains(el));
  return first || firstOnScreen(pool);
}

function scrollerOf(el: Element | null): HTMLElement | null {
  for (let node = el?.parentElement ?? null; node; node = node.parentElement) {
    const overflow = getComputedStyle(node).overflowY;
    if ((overflow === "auto" || overflow === "scroll") && node.scrollHeight > node.clientHeight) {
      return node;
    }
  }
  return document.scrollingElement as HTMLElement | null;
}

/** What scrolls around `el`, or the page when nothing does (the sidebar). */
function pageScroller(el: Element | null): HTMLElement | null {
  const own = scrollerOf(el);
  return own && own !== document.scrollingElement ? own : document.querySelector<HTMLElement>("main");
}

/** With the focus on nothing that scrolls (the bar at the top, a dialog's
 *  buttons): the widest thing there that does. */
function biggestScroller(root: Element | Document): HTMLElement | null {
  let best: HTMLElement | null = null;
  let area = 0;
  for (const el of root.querySelectorAll<HTMLElement>("*")) {
    if (el.scrollHeight <= el.clientHeight + 1 || el.clientHeight * el.clientWidth <= area) continue;
    if (!/auto|scroll/.test(getComputedStyle(el).overflowY) || !el.checkVisibility({ visibilityProperty: true })) continue;
    best = el;
    area = el.clientHeight * el.clientWidth;
  }
  return best;
}

/** A controller's right stick (`gamepad.ts`): `dy` pixels of whatever scrolls
 *  where the focus is, an open dialog's own list included. The focus stays. */
export function navScroll(dy: number): void {
  const root = scope();
  const active = document.activeElement;
  const own = active && root.contains(active) ? scrollerOf(active) : null;
  const scroller = own && own !== document.scrollingElement && root.contains(own) ? own : biggestScroller(root);
  if (!scroller) return;
  pointerRests(true);
  scroller.scrollBy({ top: dy, behavior: "instant" });
}

/** What the arrows have the focus on; null once the pointer takes over. */
export const navMarked = writable<HTMLElement | null>(null);

/** Whether the keyboard or a controller is what moves around right now: set by
 *  their first press, cleared by a click or the mouse wheel. The controller
 *  hints only show while it is, since with a mouse in hand they say nothing. */
export const navByKeys = writable(false);
let markedControl: HTMLElement | null = null;
let publishing = false;
/** Bumped by every `move`, to tell when another one ran inside its `focus()`. */
let moves = 0;

/**
 * `navMarked` catches up a moment later, never at once. The focus can move
 * while Svelte is redrawing (the focused control removed, a dialog closing),
 * and Svelte throws on any state written then. The throw cut the redraw short:
 * on Windows, whose engine reports the focus leaving a removed control and
 * WebKitGTK's does not, Escape out of a dialog froze the hint on «Cerrar» and
 * on the controller's buttons for good (Oct 2026).
 */
function publish(): void {
  if (publishing) return;
  publishing = true;
  queueMicrotask(() => {
    publishing = false;
    navMarked.set(markedControl);
  });
}

function unmark(): void {
  marked?.removeAttribute("data-nav-focus");
  marked = null;
  markedControl = null;
  publish();
}

function move(el: HTMLElement, scroll = true): void {
  const mine = ++moves;
  el.focus({ preventScroll: true });
  // Sent on from inside that focus: a `focusin` handler moved it again (the
  // grid, entered from the page, hands it to the chosen cover). That move has
  // marked and scrolled; marking `el` as well lit two covers, and the next
  // arrow only took the mark off one of them, so the other stayed lit for
  // good (months of it, found 12-12-2026).
  if (mine !== moves) return;
  reading = null;
  // Our own mark, not `:focus-visible`: WebKitGTK leaves that off a control
  // focused from script after a click. Settings clicked, then Up onto
  // Hoard-Wrapped: the focus was there and nothing showed (Linux, Oct 2026).
  const visual = visualOf(el);
  // Only ever one: whatever way a mark was left behind (a control redrawn or
  // gone inert under it, which takes the focus without a `focusout`), it goes
  // when the next one is put on.
  for (const old of document.querySelectorAll("[data-nav-focus]")) {
    if (old !== visual) old.removeAttribute("data-nav-focus");
  }
  visual.setAttribute("data-nav-focus", "");
  marked = visual;
  markedControl = el;
  publish();
  lastEl = el;
  lastRect = visual.getBoundingClientRect();
  movedAt = performance.now();
  if (scroll) {
    // A card is shown whole, cover and details, not only the button inside it,
    // and glides there rather than jumping.
    const frame = el.closest("[data-nav-frame]");
    // A glide still running from the last card kept scrolling under the next
    // control, and a dropdown closes on any scroll: Enter on «Ordenar por»,
    // reached from the games, opened nothing. It stops here.
    const scroller = frame ? null : pageScroller(el);
    scroller?.scrollTo({ top: scroller.scrollTop, behavior: "instant" });
    // The page follows the focus and keeps it near the middle, not riding the
    // edge it came in by (Settings, going down: the control sat on the bottom
    // edge). What is taller than most of the screen (the grid of games taken
    // as a layer, a big card) only comes into view.
    const shown = frame ?? visual;
    const tall = shown.getBoundingClientRect().height > window.innerHeight * 0.6;
    shown.scrollIntoView({
      block: tall ? "nearest" : "center",
      inline: "nearest",
      behavior: frame ? "smooth" : "auto",
    });
  }
}

/**
 * The bumpers change page from inside one, and leaving the focus on the sidebar
 * would cost an Enter on every change. Once the page has come up (lazy routes
 * take a moment) the focus goes onto its top layer, as a console's tabs do,
 * unless the user has moved on by then. Enter on an entry does not come here:
 * whoever is on the sidebar went there on purpose.
 */
function followInto(entry: HTMLElement): void {
  const before = currentPage();
  let ticks = 0;
  const check = () => {
    if (document.activeElement !== entry) return;
    const page = currentPage();
    if (page && page !== before && entry.getAttribute("aria-current") === "page") {
      const start = startOf(page, candidates(document, null));
      if (start) {
        move(start);
        return;
      }
    }
    if (++ticks < 30) setTimeout(check, 100);
  };
  setTimeout(check, 100);
}

/**
 * Escape out of a page with no sidebar entry of its own (a game's history),
 * back to the page it was opened from and onto the card it was opened from, so
 * the user is where they left. Opened some other way (the app starting on it),
 * its own way back.
 */
function leavePage(page: Element): boolean {
  const back = page.querySelector<HTMLElement>("[data-nav-back]");
  if (!back || sidebarEntry()) return false;
  const here = location.hash;
  const from = cameFrom && cameFrom.to === here && cameFrom.route !== here ? cameFrom : null;
  if (from) location.hash = from.route;
  else back.click();
  const key = from?.key ?? null;
  let ticks = 0;
  const check = () => {
    const now = document.activeElement;
    if (!keys || (now && now !== document.body && !page.contains(now))) return;
    const next = currentPage();
    if (next && next !== page) {
      const card = key ? next.querySelector<HTMLElement>(`[data-nav-key="${CSS.escape(key)}"]`) : null;
      // The cards can come in seconds after the page does (the Panel took
      // over 5 s once, 18-11): its start only when they are in and this one
      // is not among them, or when it never comes.
      const settled = !key || next.querySelector("[data-nav-key]") !== null || ticks >= 80;
      const target = card ?? (settled ? startOf(next, candidates(document, null)) : null);
      if (target) {
        move(target);
        return;
      }
    }
    if (++ticks < 100) setTimeout(check, 100);
  };
  setTimeout(check, 0);
  return true;
}

function atPoint(r: DOMRect): HTMLElement | null {
  for (const node of document.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2)) {
    const hit =
      node.closest<HTMLElement>(FOCUSABLE) ??
      node.closest("label")?.querySelector<HTMLElement>(FOCUSABLE) ??
      null;
    if (hit && !hit.closest("[inert]")) return hit;
  }
  return null;
}

/**
 * After Enter, the control may redraw, or go disabled while it works (a switch
 * saving, Sync turning on), and the browser drops the focus on the page. For two
 * seconds it is put back on that control, or on whatever took its place; if
 * anything else takes the focus meanwhile (a dialog), that stands.
 *
 * Watched the whole time, not checked once: a disabled control stays the active
 * element for a moment and only then does the browser let go of it, so a first
 * look found nothing wrong (a switch in Settings, Oct 2026).
 */
function keepPlace(el: HTMLElement): void {
  const rect = rectOf(el);
  const inDialog = el.closest(IN_DIALOG) !== null;
  const entry = el.matches("aside [data-nav-entry]");
  const route = location.hash;
  let ticks = 0;
  let current = el;
  const check = () => {
    const now = document.activeElement;
    const lost = !now || now === document.body || (now === current && !current.matches(FOCUSABLE));
    if (now && now !== document.body && now !== current) return;
    if (lost && location.hash !== route) {
      // It opened another page (a cover, its game's history): that page's
      // start once it is up, not whatever now sits where the control was. A
      // page not in layers is given a moment to come up before the sidebar.
      // A sidebar entry opened its page without going in, so back onto it.
      const page = currentPage();
      const start = entry
        ? sidebarEntry()
        : page
          ? startOf(page, candidates(document, null))
          : ticks >= 10
            ? begin(document)
            : null;
      if (start) {
        current = start;
        move(start);
      }
    } else if (lost) {
      const back =
        el.isConnected && el.matches(FOCUSABLE)
          ? el
          : inDialog && !el.isConnected && outside?.isConnected
            ? outside
            : atPoint(rect);
      if (back) {
        current = back;
        move(back, false);
      }
    }
    if (++ticks < 20) setTimeout(check, 100);
  };
  setTimeout(check, 0);
}

/** The pointer is left alone while the keys drive, until it moves again
 *  (`html.nav-still`, `console.css`): a cover under a resting pointer kept its
 *  hover, grown and with its pencil up, a second lit cover beside the one the
 *  arrows were on. */
function pointerRests(still: boolean): void {
  document.documentElement.classList.toggle("nav-still", still);
}

/** Keys that move nothing here: held for a shortcut of the system's, or a
 *  lock. Super alone opens the launcher on the way to another app, Shift is
 *  half of Win+Shift+S for a screenshot. The engine takes any of them as
 *  the keyboard in use and rings the control last clicked (`:focus-visible`;
 *  WebKitGTK for Super, Chromium and so WebView2 for Shift, both checked
 *  14-12-2026): the green ring seen «al salir de la app». */
const STILL_KEYS = new Set([
  "Shift",
  "Control",
  "Alt",
  "AltGraph",
  "Meta",
  "OS",
  "Super",
  "Hyper",
  "Fn",
  "FnLock",
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "PrintScreen",
  "Unidentified",
]);
const stillKey = (key: string) =>
  STILL_KEYS.has(key) || /^(Audio|Media|Brightness|Launch|Browser)/.test(key);

/** The focus came with a click and no key has moved it since
 *  (`html.pointer-led`, `app.css`): the engine's ring stays off. */
function pointerLed(on: boolean): void {
  document.documentElement.classList.toggle("pointer-led", on);
}

function onKeydown(e: KeyboardEvent): void {
  // By its place on the keyboard: WebKitGTK names Shift+Tab «Unidentified», as
  // it does the volume keys.
  const tab = e.code === "Tab";
  if (!tab && stillKey(e.key)) return;
  pointerLed(false);
  const fresh = !keys;
  keys = true;
  navByKeys.set(true);
  pointerRests(true);
  const active =
    document.activeElement instanceof HTMLElement && document.activeElement !== document.body
      ? document.activeElement
      : null;
  if (tab && !e.defaultPrevented && !e.isComposing && !e.ctrlKey && !e.altKey && !e.metaKey) {
    if (tabInside(active, e.shiftKey)) e.preventDefault();
    return;
  }
  if (e.isComposing || e.altKey || e.metaKey || e.shiftKey) return;
  // A control that took Enter for itself (choosing in a `Select`) can still go
  // disabled while the choice saves.
  if (e.defaultPrevented) {
    if (e.key === "Enter" && active) keepPlace(active);
    return;
  }

  if (e.ctrlKey) {
    if (e.key.toLowerCase() === "z" && !typing(active)) {
      if (undoBack()) e.preventDefault();
      return;
    }
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !(active instanceof HTMLTextAreaElement)) {
      const scroller = pageScroller(active);
      if (!scroller) return;
      e.preventDefault();
      scroller.scrollBy({
        top: (e.key === "ArrowDown" ? 0.4 : -0.4) * scroller.clientHeight,
        behavior: "smooth",
      });
    }
    return;
  }

  if ((e.key === "q" || e.key === "Q" || e.key === "e" || e.key === "E") && !typing(active)) {
    if (scope() !== document) return;
    e.preventDefault();
    navSwitchPage(e.key.toLowerCase() === "e" ? 1 : -1);
    return;
  }

  if (e.key === "Escape") {
    const root = scope();
    const up = active && layerOf(active, root);
    const page = currentPage();
    if (!up && root === document && page && (!active || page.contains(active)) && leavePage(page)) {
      e.preventDefault();
      return;
    }
    // Above a page's layers there is one more level: its entry in the sidebar.
    const back = up ?? (root === document && active?.closest("[data-nav-page]") ? pageBack() : null);
    if (!(back instanceof HTMLElement)) return;
    e.preventDefault();
    move(back);
    return;
  }

  if (e.key === "Enter") {
    if (!active) {
      // On nothing yet: it shows where the arrows are, as the first of them
      // would. Over a window that came up by itself it did nothing at all.
      const root = scope();
      const start = e.isTrusted && root === document ? null : begin(root);
      if (start) {
        e.preventDefault();
        move(start);
      }
      return;
    }
    if (active.matches(LAYER)) {
      e.preventDefault();
      const first = inside(active);
      if (first) move(first);
      return;
    }
    const native = active instanceof HTMLButtonElement || active instanceof HTMLAnchorElement;
    if (native && active.closest("aside")) {
      const page = currentPage();
      if (page && active.getAttribute("aria-current") === "page") {
        // Already on that page: Enter goes into it.
        e.preventDefault();
        const start = startOf(page, candidates(document, null));
        if (start) move(start);
        return;
      }
      // Another page's entry only opens it: the focus stays on the entry,
      // and the next Enter goes in.
    }
    // Nor does it send a form for one (the server address, the access key).
    if (!e.isTrusted && active instanceof HTMLInputElement && typing(active) && active.form) {
      e.preventDefault();
      active.form.requestSubmit();
      return;
    }
    const box =
      active instanceof HTMLInputElement && (active.type === "checkbox" || active.type === "radio");
    // An Enter from a controller (`gamepad.ts`) is a made-up event, and the
    // engine presses nothing for one of those: not even a plain button.
    const madeUp = !e.isTrusted && native;
    if (box || madeUp || (!native && PRESSABLE.has(active.getAttribute("role") ?? ""))) {
      e.preventDefault();
      active.click();
    }
    feelPress(active);
    keepPlace(active);
    return;
  }

  const dir = DIRS[e.key];
  if (!dir) return;
  if (active && fieldKeepsArrow(active, dir)) {
    if (e.isTrusted) return;
    // A controller's arrow is made up too, and moves neither the caret nor a
    // slider by itself: it stuck in both. Done here; what cannot be (a line
    // up in a long text) leaves the field instead.
    if (nudge(active, dir)) {
      e.preventDefault();
      return;
    }
  }
  // An open dropdown's list is still on screen; Left and Right are not a way out.
  if (active?.getAttribute("role") === "combobox" && active.getAttribute("aria-expanded") === "true") {
    return;
  }

  const root = scope();
  const inScope = (el: Element) => root === document || root.contains(el);
  // After the pointer, with nothing focused (a click on empty space), the
  // arrows start where `begin` says rather than from where the focus was
  // before the click: that was often somewhere with no ring at all, and finding
  // the cursor took a handful of presses (Oct 2026). A control the click did
  // focus is a fine place to start from, and the arrow moves straight away.
  if (fresh && !(active && inScope(active))) {
    e.preventDefault();
    const start = begin(root);
    if (start) move(start);
    else leaveHang(root, dir);
    return;
  }
  // Where to start: the focus, or where it last was when Enter or a redraw lost it.
  let origin: HTMLElement | null = active && inScope(active) ? active : null;
  let from: DOMRect | null = origin ? rectOf(origin) : null;
  // A dialog closed under the focus (Escape, its close button): back to the
  // control that opened it.
  if (!origin && root === document && lastEl && !lastEl.isConnected && outside?.isConnected) {
    e.preventDefault();
    move(outside);
    return;
  }
  // The page under it changed (Enter on a link, then the arrows): from the new
  // page's start.
  if (!origin && root === document && lastEl && !lastEl.isConnected && lastRoute !== location.hash) {
    e.preventDefault();
    const start = begin(root);
    if (start) move(start);
    return;
  }
  if (!origin && lastEl && lastRect && inScope(lastEl)) {
    origin = lastEl.isConnected ? lastEl : null;
    from = origin ? rectOf(origin) : lastRect;
  }
  // Scrolled out of sight (Ctrl+arrows, the wheel): start again from what is on screen.
  const gliding = performance.now() - movedAt < 700;
  let away: HTMLElement | null = null;
  if (from && !gliding && origin !== reading && (from.bottom < 0 || from.top > window.innerHeight)) {
    from = null;
    away = origin;
  }

  // Inside a layer the arrows stay in it, until its edge.
  const layer = origin ? layerOf(origin, root) : null;
  let measured: HTMLElement[] | null = null;
  const pool = () => (measured ??= candidates(root, layer));
  e.preventDefault();
  let target: HTMLElement | null;
  if (from) {
    const region = origin
      ? regionOf(origin)
      : regionOf(document.elementFromPoint(from.left + from.width / 2, from.top + from.height / 2) ?? document.body);
    // Zones, chosen over plain distance on 13-12-2026 after trying both with a
    // controller. Inside a layer or a dialog, distance as before.
    const zoned = !!origin && layer === null && root === document;
    target = origin?.hasAttribute(`data-nav-${dir}`) ? linked(origin, dir, pool()) : null;
    if (!target && zoned && origin) {
      target = zoneStep(from, dir, origin, nearRows(origin)) ?? zoneStep(from, dir, origin, pool());
      const leaving = !target || zoneOf(target) !== zoneOf(origin);
      if ((dir === "down" && leaving) || (dir === "up" && reading === origin)) {
        if (readOn(origin, dir)) return;
      }
    } else if (!target) {
      const boxes = pool()
        .filter((el) => el !== origin)
        .map((el) => ({ el, r: rectOf(el) }));
      target = pick(from, dir, region, boxes, layer !== null);
    }
    // Into a page in layers from beside it (the sidebar).
    const page = target?.closest<HTMLElement>("[data-nav-page]");
    if (page && region !== page && root === document) target = startOf(page, pool()) ?? target;
  } else {
    // In the zone they were in: scrolled down the covers, an arrow went all
    // the way back up to the chosen game.
    // Whole ones first: a row half under the bar pulled the page back up.
    const near = away && !layer && root === document ? inSight(pool().filter((el) => zoneOf(el) === zoneOf(away))) : [];
    const edge = near.length > 0 ? (pageScroller(away)?.getBoundingClientRect().top ?? 0) : 0;
    const whole = near.filter((el) => rectOf(el).top >= edge);
    target = layer ? firstOnScreen(pool()) : near.length > 0 ? firstOnScreen(whole.length > 0 ? whole : near) : begin(root);
  }
  // Nothing that way, and the focus on nothing (what had it is gone): the
  // arrows were dead until one happened to point at something.
  if (!target && !active) target = origin && pool().includes(origin) ? origin : begin(root);
  // Into a row of tabs from outside it: onto the open one. A tab opens when the
  // arrows reach it, so landing on the nearest changed the page on the way up.
  const tabs = target?.closest('[role="tablist"]');
  if (tabs && !(origin && tabs.contains(origin))) {
    target = pool().find((el) => tabs.contains(el) && el.getAttribute("aria-selected") === "true") ?? target;
  }
  if (target) {
    move(target);
  } else if (layer === null && leaveHang(root, dir)) {
    return;
  } else if (layer instanceof HTMLElement) {
    // The edge of a layer: up one level, onto the layer itself, so an arrow
    // is a way out too and not only Escape (a game's buttons back to the game,
    // the games back to choosing between them and the bar).
    move(layer);
  } else if (dir === "up" || dir === "down") {
    // Nothing further that way: the page itself moves, so long text still reads.
    const scroller = pageScroller(origin);
    scroller?.scrollBy({ top: (dir === "down" ? 0.6 : -0.6) * scroller.clientHeight });
  }
}

/** How each open panel closes, for an arrow that leaves it. */
const closers = new WeakMap<Element, () => HTMLElement | null>();

/** Past the edge of a panel hanging from the bar: it closes and the focus goes
 *  back to its button, and sideways on to the next one. Down out of a list
 *  stays, since the list simply ends there; out of a panel with nothing to
 *  press (the eye) it reads on first and then leaves, like the rest: B was the
 *  only way out of it (27-12-2026). */
function leaveHang(root: Element | Document, dir: Dir): boolean {
  if (!(root instanceof HTMLElement) || !root.hasAttribute("data-nav-hang")) return false;
  if (dir === "up" || dir === "down") {
    const list = [...root.querySelectorAll<HTMLElement>("*")].find(
      (el) => el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY),
    );
    const left = !list
      ? 0
      : dir === "up"
        ? list.scrollTop
        : list.scrollHeight - list.clientHeight - list.scrollTop;
    if (list && left > 1) {
      list.scrollBy({ top: (dir === "down" ? 0.6 : -0.6) * list.clientHeight, behavior: "smooth" });
      return true;
    }
    if (dir === "down" && candidates(root, null).length > 0) return true;
  }
  const opener = closers.get(root)?.();
  if (!opener) return true;
  move(opener);
  if (dir === "left" || dir === "right") {
    const key = dir === "left" ? "ArrowLeft" : "ArrowRight";
    opener.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  }
  return true;
}

/** Where the arrows begin with nothing to go from: on a page in layers its
 *  start, otherwise the page's entry in the sidebar; the control highest on
 *  screen was the title bar's version label. The console has no sidebar: there
 *  it is what the screen marks `data-nav-start` (the chosen game, the open
 *  section), not the first tab. In a dialog, `dialogStart`. */
function begin(root: Element | Document): HTMLElement | null {
  const pool = candidates(root, null);
  if (root instanceof Element) return dialogStart(root, pool);
  const page = currentPage();
  return (
    (page && startOf(page, pool)) ||
    sidebarEntry() ||
    pool.find((el) => el.matches("[data-nav-start]")) ||
    firstOnScreen(pool)
  );
}

/** Where a dialog takes the arrows in. What it marks `data-nav-start`; with a
 *  dangerous button in it, its way out, the first button of the footer (every
 *  footer here leads with «Cancelar»); otherwise the field to type in, if any,
 *  then the way out again. Never the dangerous one: the Enter that opened the
 *  dialog could be followed by another. */
function dialogStart(dialog: Element, pool: HTMLElement[]): HTMLElement | null {
  const start = dialog.querySelector("[data-nav-start]");
  const marked = start && pool.find((el) => start.contains(el));
  if (marked) return marked;
  const safe = pool.filter((el) => !el.matches("[data-nav-danger]"));
  const inside = (row: Element | null) => row && safe.find((el) => row.contains(el));
  const way = inside(dialog.querySelector("footer"));
  if (safe.length < pool.length) return way || inside(dialog.querySelector(".cx-dlgacts")) || firstOnScreen(safe);
  return pool.find((el) => typing(el)) ?? way ?? firstOnScreen(pool);
}

/**
 * Tab with a dialog or a panel open: round what is in it. The engine's own Tab
 * went on to the app behind, where Space turned Sync off out of sight, and a
 * cover it passed became the open game under a question about deleting another
 * (27-12-2026). False with nothing open: the engine's order is the page's.
 */
function tabInside(active: HTMLElement | null, back: boolean): boolean {
  const root = scope();
  if (!(root instanceof HTMLElement)) return false;
  if (!active || !root.contains(active)) {
    // Still outside: one that came up by itself (the welcome) took no focus.
    const start = dialogStart(root, candidates(root, null));
    if (start) move(start);
    return true;
  }
  const stops = [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (el) => el !== active && el.tabIndex >= 0 && !el.closest("[inert]") && el.checkVisibility({ visibilityProperty: true }),
  );
  const side = back ? Node.DOCUMENT_POSITION_PRECEDING : Node.DOCUMENT_POSITION_FOLLOWING;
  const ahead = stops.filter((el) => active.compareDocumentPosition(el) & side);
  const next = back ? (ahead.at(-1) ?? stops.at(-1)) : (ahead[0] ?? stops[0]);
  if (!next) return true;
  move(next);
  // As the engine's Tab does: what is typed next replaces the field.
  if (next instanceof HTMLInputElement && typing(next)) next.select();
  return true;
}

function typing(el: Element | null): boolean {
  return (
    el instanceof HTMLTextAreaElement ||
    (el instanceof HTMLInputElement && TEXT_INPUTS.has(el.type)) ||
    (el instanceof HTMLElement && el.isContentEditable)
  );
}

/** The sidebar's pages, in order, or the console's sections across its top. */
function entries(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>("aside [data-nav-entry], [data-nav-tabs] [data-nav-entry]")].filter(
    (el) => el.getBoundingClientRect().width > 0,
  );
}

/** The previous (-1) or next (1) page of the sidebar: the focus goes onto its
 *  entry and then into the page once it is up.
 *  From a page with no entry (a game's history), the first or the last. */
export function navSwitchPage(step: 1 | -1): void {
  // A controller's bumpers come straight here, not through `onKeydown`: as
  // the first press they left the app thinking the mouse drove (no hints, and
  // the Collection not handing the focus to the chosen game).
  keys = true;
  navByKeys.set(true);
  pointerRests(true);
  if (scope() !== document) return;
  const list = entries();
  if (list.length === 0) return;
  forgetUndo();
  const at = list.findIndex((el) => el.getAttribute("aria-current") === "page");
  const next = at < 0 ? list[step > 0 ? 0 : list.length - 1] : list[(at + step + list.length) % list.length];
  move(next);
  next.click();
  followInto(next);
}

/** Into a dialog that just opened, as `dialogStart` says, when the keys are
 *  what is driving. */
export function navEnterDialog(dialog: HTMLElement): void {
  rememberOpener(dialog);
  if (!keys) return;
  const start = dialogStart(dialog, candidates(dialog, null));
  if (start) move(start, false);
}

/**
 * A panel that drops over the page (the bell's notifications, the eye's
 * devices). Opened from the keys, the arrows go into it and stay in it, and
 * Escape closes it and puts them back on the button that opened it. A panel
 * with nothing to press takes the focus itself, so there is still somewhere
 * for Escape to come from. `close` answers "stay" when it will not close now
 * (a dialog with something running).
 */
export function navPopup(node: HTMLElement, close: () => unknown): { destroy(): void } {
  node.setAttribute("data-nav-popup", "");
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  rememberOpener(node);
  closers.set(node, () => {
    node.removeAttribute("data-nav-popup");
    if (close() === "stay") {
      node.setAttribute("data-nav-popup", "");
      return null;
    }
    return opener?.isConnected && opener !== document.body ? opener : begin(document);
  });
  if (keys) {
    // Once the panel's own content is in.
    setTimeout(() => {
      if (!node.isConnected) return;
      const first = dialogStart(node, candidates(node, null));
      if (first) {
        move(first, false);
      } else {
        node.tabIndex = -1;
        move(node, false);
      }
    }, 0);
  }
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.defaultPrevented || scope() !== node) return;
    e.preventDefault();
    // Out of the arrows' way at once, not after it has faded.
    node.removeAttribute("data-nav-popup");
    if (close() === "stay") {
      node.setAttribute("data-nav-popup", "");
      return;
    }
    if (keys && opener?.isConnected) move(opener);
  };
  window.addEventListener("keydown", onKey);
  return {
    destroy() {
      window.removeEventListener("keydown", onKey);
    },
  };
}

/** Enter and the pad press with no `:active`, which the engine keeps for the
 *  mouse and Space: the control squeezes all the same (`console.css`,
 *  `[data-nav-press]`). Taken off again, so a second press plays it again. */
function feelPress(el: HTMLElement): void {
  el.removeAttribute("data-nav-press");
  // Read once so the engine sees the attribute go before it comes back.
  void el.offsetWidth;
  el.setAttribute("data-nav-press", "");
  const done = (e: AnimationEvent) => {
    if (e.target !== el || e.animationName !== "cx-press") return;
    el.removeAttribute("data-nav-press");
    el.removeEventListener("animationend", done);
    el.removeEventListener("animationcancel", done);
  };
  el.addEventListener("animationend", done);
  el.addEventListener("animationcancel", done);
}

/** Whether the focus last moved by keyboard rather than by pointer. */
export function byKeys(): boolean {
  return keys;
}

/** What Enter and Escape do from `el`: go into a layer or press a control, and
 *  go back up or close the dialog. Null where the key does nothing of ours (a
 *  text field takes Enter; the sidebar has nowhere above it). `pages` when the
 *  bumpers can change page, `typing` in a field to type in. */
export function navActions(el: HTMLElement): {
  enter: "enter" | "select" | null;
  back: "back" | "close" | null;
  pages: boolean;
  typing: boolean;
} {
  const root = scope();
  const inField = typing(el);
  const enter = el.matches(LAYER) ? "enter" : inField || el === root ? null : "select";
  if (root !== document && root.contains(el)) {
    return { enter, back: "close", pages: false, typing: inField };
  }
  const up = layerOf(el, root) ?? (el.closest("[data-nav-page]") ? pageBack() : null);
  const back = up && (up !== el || el.matches("[data-nav-back]")) ? "back" : null;
  return { enter, back, pages: entries().length > 1, typing: inField };
}

/**
 * What B did, worked out by comparing before and after it, so that every
 * dialog and page can be come back to without each saying how (`navUndo.ts`).
 * Heard first, on the way down: some handlers keep the key to themselves.
 */
function watchBack(e: KeyboardEvent): void {
  if (e.key !== "Escape" || e.repeat || e.isComposing) return;
  const from = document.activeElement instanceof HTMLElement ? document.activeElement : document.body;
  const root = scope();
  const hash = location.hash;
  const offers = undoOffers();
  const typed = keepTyped(root);
  setTimeout(() => {
    // Whoever closed it said how to bring it back.
    if (undoOffers() !== offers) return;
    if (root instanceof Element) {
      const opener = scope() === root ? null : openerOf(root);
      if (!opener) return;
      offerUndo(() => {
        opener.click();
        typed(scope);
      });
    } else if (location.hash !== hash) {
      offerUndo(() => {
        location.hash = hash;
        typed(scope);
        startWhenDrawn();
      });
    } else if (from !== document.body && from.isConnected && document.activeElement !== from) {
      offerUndo(() => move(from));
    }
  }, 60);
}

/** The page's start, once it is there to go to and unless something else took
 *  the focus first. */
export function startWhenDrawn(): void {
  const before = document.activeElement;
  let ticks = 0;
  const check = () => {
    const now = document.activeElement;
    const gone = !now || now === document.body;
    if (!gone && now !== before) return;
    const start = gone && ticks > 1 ? begin(document) : null;
    if (start) move(start);
    else if (++ticks < 20) setTimeout(check, 60);
  };
  setTimeout(check, 60);
}

/** Focus `el` as the arrows would, ring included. */
export function navFocus(el: HTMLElement): void {
  move(el);
}

export function installSpatialNav(): void {
  watchPresses();
  window.addEventListener("keydown", watchBack, { capture: true });
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("hashchange", (e) => {
    // svelte-spa-router's replace() fires a plain Event("hashchange") with no oldURL.
    if (!e.oldURL) return;
    const route = new URL(e.oldURL).hash;
    const key = keys
      ? lastEl && lastRoute === route
        ? (lastEl.closest("[data-nav-key]")?.getAttribute("data-nav-key") ?? null)
        : null
      : pressed?.route === route
        ? pressed.key
        : null;
    cameFrom = { route, to: location.hash, key };
  });
  // The window losing focus (another app in front) is not the focus leaving:
  // the control stays focused, and unmarked it came back with no ring, so the
  // user no longer knew where the arrows were.
  document.addEventListener("focusout", (e) => {
    if (!e.relatedTarget && document.activeElement === e.target) return;
    unmark();
  });
  document.addEventListener(
    "pointerdown",
    (e) => {
      keys = false;
      pointerRests(false);
      pointerLed(true);
      // Not on what only shows for the keys (the hints, being dragged): the
      // press that grabs it must not make it vanish.
      if (!(e.target instanceof Element && e.target.closest("[data-keeps-keys]"))) navByKeys.set(false);
      unmark();
      const card = e.target instanceof Element ? e.target.closest("[data-nav-key]") : null;
      pressed = { route: location.hash, key: card?.getAttribute("data-nav-key") ?? null };
    },
    true,
  );
  // Scrolling with the wheel is the mouse too, and moves no focus.
  document.addEventListener(
    "wheel",
    () => {
      navByKeys.set(false);
      pointerRests(false);
    },
    { passive: true, capture: true },
  );
  // Moved, not only reported: the engine sends a still pointer's position
  // again after a scroll, with no movement, and that is not the hand back on it.
  document.addEventListener(
    "pointermove",
    (e) => {
      if (e.movementX !== 0 || e.movementY !== 0) pointerRests(false);
    },
    { passive: true, capture: true },
  );
  document.addEventListener("focusin", (e) => {
    if (e.target instanceof HTMLElement && e.target.matches(FOCUSABLE)) {
      lastEl = e.target;
      lastRect = rectOf(e.target);
      lastRoute = location.hash;
      // Tab moves it without `move`: the hints said nothing of Escape, and
      // offered Enter in the middle of a text field.
      if (keys) {
        markedControl = e.target;
        publish();
      }
      if (!e.target.closest(IN_DIALOG)) outside = e.target;
      const page = e.target.closest("[data-nav-page]");
      if (page) {
        let unit: Element = e.target;
        for (let layer = layerOf(unit); layer && page.contains(layer); layer = layerOf(layer)) unit = layer;
        lastOnPage.set(page, unit as HTMLElement);
      }
      let child: Element = e.target;
      for (let layer = layerOf(child); layer; child = layer, layer = layerOf(layer)) {
        remembered.set(layer, child as HTMLElement);
      }
      // Not onto the window's own buttons: coming back up to the bar lands on
      // the open section, never where one more press would close the window.
      if (e.target.closest("[data-nav-forget]")) return;
      const zone = zoneOf(e.target);
      let stop: Element = e.target;
      for (let layer = layerOf(stop); layer && zone.contains(layer); layer = layerOf(layer)) stop = layer;
      zoneLast.set(zone, stop as HTMLElement);
    }
  });
}
