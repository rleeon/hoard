/**
 * Taking back what B (Escape) just did. B closes dialogs, leaves pages and
 * drops searches with one press and no question, and a thumb resting on it
 * lost things nobody meant to leave (27-12-2026). For a few seconds after it
 * the hints offer the top face button (Ctrl+Z on a keyboard), which puts the
 * last thing back; pressed again, the one before.
 *
 * Whoever closes something B cannot reopen by itself (the tour, a search with
 * its words) says how with `offerUndo`. The rest is worked out in
 * `spatialNav.ts` (`watchBack`): the page it left, the control the focus was
 * on, or the dialog, by pressing again what opened it.
 */
import { writable } from "svelte/store";

/** How long it is offered, counted again from the last B or the last undo. */
const KEEP_MS = 8000;
const MOST = 5;

type Step = () => void;
let steps: Step[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;
let offers = 0;
let running = false;

/** Whether there is something to take back now. */
export const canUndo = writable(false);

/** Set a moment later: a dialog can close while Svelte is redrawing, and it
 *  throws on any state written then (see `publish` in `spatialNav.ts`). */
function publish(): void {
  clearTimeout(timer);
  if (steps.length > 0) timer = setTimeout(forgetUndo, KEEP_MS);
  queueMicrotask(() => canUndo.set(steps.length > 0));
}

export function offerUndo(step: Step): void {
  offers += 1;
  steps = [...steps, step].slice(-MOST);
  publish();
}

/** Grows with every offer: tells whether anyone made one meanwhile. */
export function undoOffers(): number {
  return offers;
}

export function forgetUndo(): void {
  if (running || steps.length === 0) return;
  steps = [];
  publish();
}

/** True when it took something back. */
export function undoBack(): boolean {
  const step = steps.pop();
  if (!step) return false;
  running = true;
  try {
    step();
  } finally {
    running = false;
    publish();
  }
  return true;
}

/** The control whose press is being handled right now, and only until this
 *  turn of the event loop ends. A dialog that comes up within it was opened by
 *  that press and by nothing else, so pressing it again is safe. One that came
 *  after an answer from the service (the error of a launch that failed) is
 *  not: pressing again would launch the game again. */
let pressing: HTMLElement | null = null;
const openers = new WeakMap<Element, HTMLElement>();

const CONTROL = "button, a[href], [role='button'], [role='switch'], [role='menuitem'], [role='option']";

export function watchPresses(): void {
  document.addEventListener(
    "click",
    (e) => {
      // Something else was chosen: what B left is no longer the last thing.
      forgetUndo();
      pressing = e.target instanceof Element ? e.target.closest<HTMLElement>(CONTROL) : null;
      setTimeout(() => (pressing = null), 0);
    },
    { capture: true },
  );
}

/** Called by a dialog as it comes up. */
export function rememberOpener(dialog: Element): void {
  if (pressing && !dialog.contains(pressing)) openers.set(dialog, pressing);
}

export function openerOf(dialog: Element): HTMLElement | null {
  const el = openers.get(dialog);
  return el?.isConnected ? el : null;
}

const FIELDS = "input:is([type='text'], [type='search'], [type='url'], [type='email'], [type='password'], :not([type])), textarea";

type Field = HTMLInputElement | HTMLTextAreaElement;

/** What is typed in `root`, to be put back into the same fields once `find`
 *  answers with where they came up again. */
export function keepTyped(root: Element | Document): (find: () => Element | Document | null) => void {
  const kept = [...root.querySelectorAll<Field>(FIELDS)].map((f) => f.value);
  return (find) => {
    if (!kept.some((v) => v !== "")) return;
    let ticks = 0;
    const check = () => {
      const fields = [...(find()?.querySelectorAll<Field>(FIELDS) ?? [])];
      if (fields.length === kept.length) {
        fields.forEach((f, i) => {
          if (f.value === kept[i]) return;
          f.value = kept[i];
          f.dispatchEvent(new Event("input", { bubbles: true }));
        });
      } else if (++ticks < 20) setTimeout(check, 50);
    };
    setTimeout(check, 50);
  };
}
