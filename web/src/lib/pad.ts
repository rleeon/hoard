/**
 * The site with a controller: the d-pad or the left stick move the focus to the
 * nearest control that way, the bottom button presses it, the right one goes
 * back, and the right stick scrolls. The app opens the browser to sign in, and
 * whoever got there from the sofa had to look for a mouse.
 *
 * Loaded by the layout only once the browser says there is a controller, which
 * it does when one of its buttons is pressed on the page.
 */
type Dir = 'up' | 'down' | 'left' | 'right';
type Box = { left: number; right: number; top: number; bottom: number };

const STOPS =
  'a[href], button:not(:disabled), input:not(:disabled, [type="hidden"]), select:not(:disabled), textarea:not(:disabled), summary, [tabindex]:not([tabindex="-1"])';

/** How far the stick leans to count as a press, and how far back to let go. */
const STICK_ON = 0.6;
const STICK_OFF = 0.35;
const REPEAT_AFTER = 400;
const REPEAT_EVERY = 130;

function stops(): HTMLElement[] {
  const dialogs = document.querySelectorAll<HTMLElement>('dialog[open], [role="dialog"][aria-modal="true"]');
  const root = dialogs[dialogs.length - 1] ?? document;
  return [...root.querySelectorAll<HTMLElement>(STOPS)].filter(
    (el) => !el.closest('[inert], [aria-hidden="true"]') && el.checkVisibility({ visibilityProperty: true })
  );
}

/** The space between two spans of a line; none if they overlap. */
const gap = (a0: number, a1: number, b0: number, b1: number) => Math.max(0, b0 - a1, a0 - b1);

function nearest(from: Box, dir: Dir, list: HTMLElement[]): HTMLElement | null {
  let best: HTMLElement | null = null;
  let bestScore = Infinity;
  for (const el of list) {
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) continue;
    const ahead = {
      up: from.top - r.bottom,
      down: r.top - from.bottom,
      left: from.left - r.right,
      right: r.left - from.right
    }[dir];
    if (ahead < -4) continue;
    const across = dir === 'up' || dir === 'down';
    const aside = across
      ? gap(from.left, from.right, r.left, r.right)
      : gap(from.top, from.bottom, r.top, r.bottom);
    // Sideways stays on its line; up and down may shift, at a price.
    if (!across && aside > 0) continue;
    // Between two just as near, the one that starts where this one does.
    const skew = across ? Math.abs(r.left - from.left) : Math.abs(r.top - from.top);
    const score = ahead + aside * 2 + skew * 0.05;
    if (score < bestScore) [best, bestScore] = [el, score];
  }
  return best;
}

const onScreen = (r: Box) => r.bottom > 0 && r.top < innerHeight;
const smooth = (): ScrollBehavior =>
  matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth';

function land(el: HTMLElement) {
  document.documentElement.dataset.pad = '';
  el.focus({ preventScroll: true });
  const r = el.getBoundingClientRect();
  // Clear of the bar on top, which covers the first of them.
  if (r.top < 90 || r.bottom > innerHeight - 40) el.scrollIntoView({ block: 'center', behavior: smooth() });
}

function move(dir: Dir) {
  const list = stops();
  const at = document.activeElement as HTMLElement | null;
  const box = at && list.includes(at) ? at.getBoundingClientRect() : null;
  if (!box) {
    // Nothing yet: the page's own first control, not the bar's.
    const main = document.getElementById('main');
    const first = list.find((el) => main?.contains(el) && onScreen(el.getBoundingClientRect())) ?? list[0];
    if (first) land(first);
    return;
  }
  // Scrolled away from it to read: go on from the edge the reading came in by.
  const from: Box = onScreen(box)
    ? box
    : dir === 'up'
      ? { left: 0, right: innerWidth, top: innerHeight, bottom: innerHeight }
      : { left: 0, right: innerWidth, top: 0, bottom: 0 };
  const to = nearest(from, dir, list);
  const upDown = dir === 'up' || dir === 'down';
  if (to) {
    const r = to.getBoundingClientRect();
    const far = dir === 'up' ? r.bottom < -innerHeight * 0.4 : r.top > innerHeight * 1.4;
    if (!upDown || !far) return land(to);
  }
  // A long text with no link nearby: it is read, not jumped over.
  if (upDown) scrollBy({ top: (dir === 'up' ? -0.6 : 0.6) * innerHeight, behavior: smooth() });
}

function press() {
  const at = document.activeElement as HTMLElement | null;
  if (!at || at === document.body) return move('down');
  document.documentElement.dataset.pad = '';
  const types = at instanceof HTMLTextAreaElement || (at instanceof HTMLInputElement && !/^(checkbox|radio|button|submit)$/.test(at.type));
  if (!types) at.click();
}

function back(leave: () => void) {
  const open = document.querySelector<HTMLElement>('[aria-expanded="true"]');
  const dialog = document.querySelector('dialog[open], [role="dialog"][aria-modal="true"]');
  if (!open && !dialog) return leave();
  (document.activeElement ?? document.body).dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true })
  );
}

/** Reads the controllers until the function it returns is called. `leave` is
 *  what the right button does with nothing open. */
export function startPad(leave: () => void): () => void {
  const held = new Map<string, number>();
  let frame = 0;

  /** Runs `act` when `key` goes down, and again while a direction is held. */
  function button(key: string, down: boolean, now: number, act: () => void, repeats: boolean) {
    const next = held.get(key);
    if (!down) held.delete(key);
    else if (next === undefined) {
      held.set(key, now + REPEAT_AFTER);
      act();
    } else if (repeats && now >= next) {
      held.set(key, now + REPEAT_EVERY);
      act();
    }
  }

  function read(now: number) {
    frame = requestAnimationFrame(read);
    // The window behind another one: the controller is that one's.
    if (!document.hasFocus()) return held.clear();
    for (const pad of navigator.getGamepads()) {
      if (!pad?.connected || pad.mapping !== 'standard') continue;
      const is = (i: number) => !!pad.buttons[i]?.pressed;
      const lean = (key: string, v: number) => v > (held.has(key) ? STICK_OFF : STICK_ON);
      const [x = 0, y = 0, , scroll = 0] = pad.axes;
      const key = (name: string) => `${pad.index}${name}`;
      const dirs: [Dir, number, number][] = [
        ['up', 12, -y],
        ['down', 13, y],
        ['left', 14, -x],
        ['right', 15, x]
      ];
      for (const [dir, i, v] of dirs) button(key(dir), is(i) || lean(key(dir), v), now, () => move(dir), true);
      // As in the app: Nintendo confirms with the right one.
      const swap = /057e|nintendo/i.test(pad.id);
      button(key('a'), is(swap ? 1 : 0), now, press, false);
      button(key('b'), is(swap ? 0 : 1), now, () => back(leave), false);
      if (Math.abs(scroll) > 0.2) scrollBy(0, scroll * 18);
    }
  }

  // The ring is the controller's: the mouse and the keys have their own.
  const other = () => delete document.documentElement.dataset.pad;
  addEventListener('pointerdown', other);
  addEventListener('keydown', trusted);
  function trusted(e: KeyboardEvent) {
    if (e.isTrusted) other();
  }

  frame = requestAnimationFrame(read);
  return () => {
    cancelAnimationFrame(frame);
    removeEventListener('pointerdown', other);
    removeEventListener('keydown', trusted);
  };
}
