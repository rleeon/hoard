/**
 * The console's on-screen keyboard: which field it is typing into, if any.
 *
 * A on a text field opens it when what is in the user's hands is a controller
 * (`navInput`); from a keyboard, Enter keeps doing what it did (sending the
 * form). It is caught in the capture phase, ahead of `spatialNav.ts`, which
 * would otherwise send the server address half typed. The keyboard itself is
 * `console/Keyboard.svelte`; the system's one is a key on it.
 */
import { get, writable } from "svelte/store";
import { navInput, takePad } from "../actions/gamepad";
import { byKeys, navFocus } from "../actions/spatialNav";

export type TypingInto = HTMLInputElement | HTMLTextAreaElement;

export const keyboardTarget = writable<TypingInto | null>(null);

const TEXT = new Set(["text", "search", "url", "tel", "email", "password"]);

function isTextField(el: EventTarget | null): el is TypingInto {
  if (el instanceof HTMLTextAreaElement) return !el.readOnly && !el.disabled;
  return el instanceof HTMLInputElement && TEXT.has(el.type) && !el.readOnly && !el.disabled;
}

/** What the keyboard's "Done" does for a field that has something to keep then
 *  (a version's name). */
const onDone = new WeakMap<TypingInto, () => void>();

function padInHand(): boolean {
  const hands = get(navInput).kind;
  return hands === "pad" || hands === "steam";
}

export function openKeyboard(el: TypingInto): void {
  keyboardTarget.set(el);
}

/** Into a field a button just opened, with its text selected. With a
 *  controller the keyboard comes up at once: there is nothing else to do in
 *  that field, and a second press of A said nothing. */
export function typeHere(el: TypingInto, done?: () => void): void {
  if (done) onDone.set(el, done);
  if (byKeys()) navFocus(el);
  else el.focus();
  el.select();
  if (padInHand()) openKeyboard(el);
}

/** Closes it and gives the focus back to the field, where the system's
 *  keyboard, or a physical one, types next. */
export function closeKeyboard(): void {
  const el = get(keyboardTarget);
  keyboardTarget.set(null);
  if (el?.isConnected) el.focus({ preventScroll: true });
}

/** Closes it from its "Done" key. */
export function finishKeyboard(): void {
  const el = get(keyboardTarget);
  closeKeyboard();
  if (el) onDone.get(el)?.();
}

/** Writes into the field the way typing would, at the caret, and tells Svelte's
 *  `bind:value` about it. */
export function typeInto(el: TypingInto, text: string | "backspace"): void {
  const start = el.selectionStart ?? el.value.length;
  const end = el.selectionEnd ?? el.value.length;
  let value: string;
  let caret: number;
  if (text === "backspace") {
    if (start === end && start === 0) return;
    const from = start === end ? start - 1 : start;
    value = el.value.slice(0, from) + el.value.slice(end);
    caret = from;
  } else {
    value = el.value.slice(0, start) + text + el.value.slice(end);
    caret = start + text.length;
  }
  if (el.maxLength > 0 && value.length > el.maxLength) return;
  el.value = value;
  try {
    el.setSelectionRange(caret, caret);
  } catch {
    // `email` and `number` fields have no caret to place.
  }
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

/** Where the next letter goes: the caret, or the end where a field tells
 *  nothing of it (`email`). */
export function caretOf(el: TypingInto): number {
  return el.selectionEnd ?? el.value.length;
}

/** The caret one place left or right, as an arrow does in a field. */
export function moveCaret(el: TypingInto, by: 1 | -1): void {
  const at = Math.max(0, Math.min(el.value.length, caretOf(el) + by));
  try {
    el.setSelectionRange(at, at);
  } catch {
    // No caret to move in an `email` field.
  }
}

/** The field the system's keyboard was opened on, while it is up. That one
 *  reads the controller by itself, and so would the page: A wrote a letter and
 *  opened our own keyboard on top at once. */
let systemOn: TypingInto | null = null;

/** Leaves the controller to the system's keyboard until B, a click or the
 *  field losing the focus. */
export function leaveToSystem(el: TypingInto): void {
  if (systemOn) return;
  systemOn = el;
  const letGo = takePad((button) => {
    if (button === "b") end();
    return true;
  });
  const end = () => {
    systemOn = null;
    letGo();
    el.removeEventListener("blur", end);
    window.removeEventListener("pointerdown", end, true);
  };
  el.addEventListener("blur", end);
  window.addEventListener("pointerdown", end, true);
}

export function installKeyboard(): void {
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Enter" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      if (!isTextField(e.target) || get(keyboardTarget) || systemOn) return;
      if (!padInHand()) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      openKeyboard(e.target);
    },
    { capture: true },
  );
  // The keys take the focus while they type, but the field has not been left:
  // a version's name and the list's search close when the focus goes, and took
  // the field away from under the keyboard.
  window.addEventListener(
    "blur",
    (e) => {
      if (e.target === get(keyboardTarget)) e.stopImmediatePropagation();
    },
    { capture: true },
  );
}
