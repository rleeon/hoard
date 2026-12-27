/**
 * A controller, turned into what the arrow navigation already understands
 * (`spatialNav.ts`): the d-pad and the left stick are the arrows, the bottom
 * face button is Enter, the right one Escape, and the bumpers change page. A
 * direction held down repeats, as a key does. The top face button takes back
 * the last B (`navUndo.ts`), and the right stick scrolls. The rest (the left
 * face button, the left stick's
 * click, the menu button) mean something only to a screen that asks for them
 * with `takePad`: the on-screen keyboard.
 *
 * On Linux the controller comes from `src/gamepad.rs`: Ubuntu's WebKitGTK has
 * no Gamepad API. WebView2 and macOS's engine have it, and there it is read
 * here.
 *
 * Steam may already be turning the same controller into keys (the Deck, or a
 * pad under Steam's desktop layout), and then every press would land twice. A
 * press here waits a moment and is dropped when the same key came in around
 * it. That is also how the hint knows what is in the user's hands (`navInput`).
 */

import { listen } from "@tauri-apps/api/event";
import { get, writable } from "svelte/store";

import { osTag } from "../os";
import { confirmsRight, familyFor, padConfirm, padGlyphs } from "../stores/padPrefs";
import { undoBack } from "./navUndo";
import { navScroll, navSwitchPage } from "./spatialNav";

export type PadFamily = "xbox" | "playstation" | "nintendo" | "steam";
/** By position: `a` bottom, `b` right, `x` left, `y` top, `ls` the left stick's
 *  click, `menu` the one on the right of the middle (Options, Start, +). */
export type PadButton =
  | "up"
  | "down"
  | "left"
  | "right"
  | "a"
  | "b"
  | "x"
  | "y"
  | "lb"
  | "rb"
  | "ls"
  | "menu";

/** What is driving the app: `pad` a controller read here, `steam` a
 *  controller whose presses arrive as keys, `keys` the keyboard (a key with
 *  no controller press round it), `both` nothing pressed yet, which is drawn
 *  as the keyboard: whoever only moves the mouse never presses anything, and
 *  the tour told them to skip it with a controller's button. A key with no
 *  controller seen yet is the keyboard too: it was `both` until 12-12-2026,
 *  and a keyboard-only user saw L1/R1 and A forever. Steam's own keys still
 *  read as `steam`, the controller's press coming in beside them. */
export type NavInput = { kind: "both" | "keys" | "pad" | "steam"; family: PadFamily };
export const navInput = writable<NavInput>({ kind: "both", family: "steam" });

const KEY: Partial<Record<PadButton, string>> = {
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
  a: "Enter",
  b: "Escape",
  lb: "q",
  rb: "e",
};
const KEYS = new Set(Object.values(KEY));
const DIRECTIONS = new Set<PadButton>(["up", "down", "left", "right"]);

/** How long a press waits for Steam's key, and how far apart the two can be. */
const WAIT_MS = 60;
const NEAR_MS = 150;
const FIRST_REPEAT_MS = 400;
const REPEAT_MS = 110;
/** What a screen asked to have repeated (letters rubbed out): 12 a second. */
const TAKEN_REPEAT_MS = 83;

/** What a screen does with a button before the app does: false leaves it to
 *  the app, "repeat" does it again for as long as it is held. */
export type PadTaker = (button: PadButton) => boolean | "repeat";
const takers: PadTaker[] = [];

/** The pad goes to `taker` first until the function returned is called. */
export function takePad(taker: PadTaker): () => void {
  takers.push(taker);
  return () => {
    const i = takers.indexOf(taker);
    if (i >= 0) takers.splice(i, 1);
  };
}

let family: PadFamily = "steam";
/** Real keys and controller presses of the last second. */
const keysIn: { key: string; at: number }[] = [];
const padsIn: { key: string | undefined; at: number; family: PadFamily }[] = [];
const down = new Set<string>();
const repeats = new Map<string, number>();
const lastPress = new Map<PadButton, { pad: number; at: number }>();

function recent<T extends { at: number }>(list: T[], now: number): T[] {
  while (list.length > 0 && now - list[0].at > 1000) list.shift();
  return list;
}

function onKey(e: KeyboardEvent): void {
  if (!e.isTrusted || e.repeat) return;
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (!KEYS.has(key)) return;
  const now = performance.now();
  recent(keysIn, now).push({ key, at: now });
  const pad = padsIn.find((p) => p.key === key && now - p.at < NEAR_MS);
  if (pad) navInput.set({ kind: "steam", family: pad.family });
  else navInput.set({ kind: "keys", family });
}

/** A click puts the controller down. Not when Steam drives: its trackpads are
 *  the mouse, and they are the controller. */
function onPointer(e: PointerEvent): void {
  if (!e.isTrusted || e.pointerType !== "mouse") return;
  if (get(navInput).kind === "pad") navInput.set({ kind: "keys", family });
}

function fire(button: PadButton): void {
  if (!document.hasFocus()) return;
  if (button === "lb" || button === "rb") {
    navSwitchPage(button === "rb" ? 1 : -1);
    return;
  }
  if (button === "y") undoBack();
  if (!KEY[button]) return;
  const target = document.activeElement instanceof HTMLElement ? document.activeElement : document.body;
  target.dispatchEvent(new KeyboardEvent("keydown", { key: KEY[button], bubbles: true, cancelable: true }));
}

function stop(id: string): void {
  clearTimeout(repeats.get(id));
  repeats.delete(id);
}

/** The face buttons as chosen in Settings: `a` and `b` are the bottom and
 *  right buttons as they come in, and the right one may be the one that
 *  confirms. */
function chosen(button: PadButton, from: PadFamily): PadButton {
  if (button !== "a" && button !== "b") return button;
  if (!confirmsRight(get(padConfirm), familyFor(get(padGlyphs), from))) return button;
  return button === "a" ? "b" : "a";
}

function press(pad: number, raw: PadButton, from: PadFamily): void {
  family = from;
  // Steam's keys, when it sends them, follow its own layout: the dedupe below
  // compares what the button is, and only what it does here is swapped.
  const button = chosen(raw, from);
  const now = performance.now();
  // The same press from a second device: Steam's virtual controller copies
  // the real one.
  const before = lastPress.get(raw);
  if (before && before.pad !== pad && now - before.at < 40) return;
  lastPress.set(raw, { pad, at: now });
  const key = KEY[raw];
  recent(padsIn, now).push({ key, at: now, family: from });
  const id = `${pad}:${raw}`;
  down.add(id);
  setTimeout(() => {
    if (key && recent(keysIn, performance.now()).some((k) => k.key === key && Math.abs(k.at - now) < NEAR_MS)) {
      // Steam sent it as a key already, and the key has done the work.
      navInput.set({ kind: "steam", family: from });
      return;
    }
    navInput.set({ kind: "pad", family: from });
    const taker = document.hasFocus() ? takers[takers.length - 1] : undefined;
    const took = taker?.(button) ?? false;
    if (!took) fire(button);
    if (took ? took !== "repeat" : !DIRECTIONS.has(button)) return;
    if (!down.has(id)) return;
    stop(id);
    const again = () => {
      if (!took) fire(button);
      // Gone with its screen, or with the control it was held on.
      else if (!takers.includes(taker!) || taker!(button) !== "repeat") return stop(id);
      repeats.set(id, window.setTimeout(again, took ? TAKEN_REPEAT_MS : REPEAT_MS));
    };
    repeats.set(id, window.setTimeout(again, FIRST_REPEAT_MS));
  }, WAIT_MS);
}

function release(pad: number, button: PadButton): void {
  const id = `${pad}:${button}`;
  down.delete(id);
  stop(id);
}

/** The right stick, up or down from -1 to 1, and 0 at rest. */
let lean = 0;
let rolling = false;
/** Where a worn stick can come to rest. */
const REST = 0.25;

function leanTo(v: number, from: PadFamily): void {
  lean = Math.abs(v) > REST ? v : 0;
  if (lean === 0 || rolling || !document.hasFocus()) return;
  family = from;
  rolling = true;
  let before = performance.now();
  const roll = (now: number) => {
    // Steam's own layout makes that stick the mouse, and it is Steam's then.
    if (lean === 0 || takers.length > 0 || get(navInput).kind === "steam") {
      rolling = false;
      return;
    }
    if (get(navInput).kind !== "pad") navInput.set({ kind: "pad", family: from });
    // A little over a screenful a second with the stick all the way.
    navScroll(lean * window.innerHeight * 0.0012 * Math.min(now - before, 50));
    before = now;
    requestAnimationFrame(roll);
  };
  requestAnimationFrame(roll);
}

function familyOf(id: string): PadFamily {
  if (/054c|playstation|dualsense|dualshock/i.test(id)) return "playstation";
  if (/057e|nintendo|pro controller/i.test(id)) return "nintendo";
  if (/28de|steam/i.test(id)) return "steam";
  return "xbox";
}

/** The engine's own Gamepad API, polled once a frame while a controller is
 *  connected. Standard layout: 0 to 3 the bottom, right, left and top face
 *  buttons, 4 and 5 the bumpers, 9 the menu button, 10 the left stick's click,
 *  12 to 15 the d-pad. The fourth axis is the right stick, up and down. */
function readEngine(): void {
  const STANDARD: [PadButton, number][] = [
    ["a", 0],
    ["b", 1],
    ["x", 2],
    ["y", 3],
    ["lb", 4],
    ["rb", 5],
    ["menu", 9],
    ["ls", 10],
    ["up", 12],
    ["down", 13],
    ["left", 14],
    ["right", 15],
  ];
  const held = new Map<number, Set<PadButton>>();
  let running = false;
  const frame = () => {
    let any = false;
    let furthest: Gamepad | null = null;
    const pads = navigator.getGamepads().filter((gp) => gp?.connected);
    // Unplugged, or out of battery, with a direction held: let go of it, or
    // it went on repeating with nothing left to release it.
    for (const [index, was] of held) {
      if (pads.some((gp) => gp?.index === index)) continue;
      for (const b of was) release(index, b);
      held.delete(index);
    }
    for (const gp of pads) {
      if (!gp) continue;
      any = true;
      const was = held.get(gp.index) ?? new Set<PadButton>();
      const now = new Set<PadButton>();
      for (const [button, i] of STANDARD) {
        if (gp.mapping === "standard" || i < 2) {
          if (gp.buttons[i]?.pressed) now.add(button);
        }
      }
      // The stick leans: pressed past 0.6, let go back under 0.35.
      const [x = 0, y = 0] = gp.axes;
      const lean = (button: PadButton, v: number) => {
        if (v > (was.has(button) ? 0.35 : 0.6)) now.add(button);
      };
      lean("left", -x);
      lean("right", x);
      lean("up", -y);
      lean("down", y);
      for (const b of now) if (!was.has(b)) press(gp.index, b, familyOf(gp.id));
      for (const b of was) if (!now.has(b)) release(gp.index, b);
      held.set(gp.index, now);
      // Only where the axes are known: elsewhere the fourth can be a trigger,
      // which rests at one end.
      const tilt = (g: Gamepad | null) => Math.abs(g?.axes[3] ?? 0);
      if (gp.mapping === "standard" && tilt(gp) > tilt(furthest)) furthest = gp;
    }
    leanTo(furthest?.axes[3] ?? 0, furthest ? familyOf(furthest.id) : family);
    if (any) requestAnimationFrame(frame);
    else running = false;
  };
  window.addEventListener("gamepadconnected", () => {
    if (running) return;
    running = true;
    requestAnimationFrame(frame);
  });
}

export function installGamepad(): void {
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("pointerdown", onPointer, true);
  window.addEventListener("blur", () => {
    for (const id of [...repeats.keys()]) stop(id);
    down.clear();
    lean = 0;
  });
  if (osTag() === "linux") {
    void listen<{ button: PadButton; pressed: boolean; family: PadFamily; pad: number }>(
      "gamepad",
      ({ payload: p }) => {
        if (p.pressed) press(p.pad, p.button, p.family);
        else release(p.pad, p.button);
      },
    ).catch(() => {});
    void listen<{ lean: number; family: PadFamily }>("gamepad-scroll", ({ payload: p }) =>
      leanTo(p.lean, p.family),
    ).catch(() => {});
  } else if (typeof navigator.getGamepads === "function") {
    readEngine();
  }
}
