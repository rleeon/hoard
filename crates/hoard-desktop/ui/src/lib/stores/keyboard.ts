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
import { navInput } from "../actions/gamepad";

export type TypingInto = HTMLInputElement | HTMLTextAreaElement;

export const keyboardTarget = writable<TypingInto | null>(null);

const TEXT = new Set(["text", "search", "url", "tel", "email", "password"]);

function isTextField(el: EventTarget | null): el is TypingInto {
  if (el instanceof HTMLTextAreaElement) return !el.readOnly && !el.disabled;
  return el instanceof HTMLInputElement && TEXT.has(el.type) && !el.readOnly && !el.disabled;
}

export function openKeyboard(el: TypingInto): void {
  keyboardTarget.set(el);
}

/** Closes it and gives the focus back to the field, where the system's
 *  keyboard, or a physical one, types next. */
export function closeKeyboard(): void {
  const el = get(keyboardTarget);
  keyboardTarget.set(null);
  if (el?.isConnected) el.focus({ preventScroll: true });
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

export function installKeyboard(): void {
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Enter" || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      if (!isTextField(e.target) || get(keyboardTarget)) return;
      const hands = get(navInput).kind;
      if (hands !== "pad" && hands !== "steam") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      openKeyboard(e.target);
    },
    { capture: true },
  );
}
