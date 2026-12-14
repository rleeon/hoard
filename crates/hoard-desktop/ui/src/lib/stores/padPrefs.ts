/**
 * How the controller reads on this device: which labels the hints show, and
 * which face button confirms. Kept here and not in the service's prefs: it is
 * about the controller in these hands, not the account.
 */
import { writable, type Writable } from "svelte/store";
import type { PadFamily } from "../actions/gamepad";

export type GlyphChoice = "auto" | PadFamily;
export type ConfirmChoice = "auto" | "bottom" | "right";

function kept<T extends string>(key: string, fallback: T, allowed: readonly T[]): Writable<T> {
  let start = fallback;
  try {
    const v = localStorage.getItem(key) as T | null;
    if (v && allowed.includes(v)) start = v;
  } catch {
    /* best-effort */
  }
  const store = writable<T>(start);
  store.subscribe((v) => {
    try {
      localStorage.setItem(key, v);
    } catch {
      /* best-effort */
    }
  });
  return store;
}

export const GLYPH_CHOICES = ["auto", "xbox", "playstation", "nintendo", "steam"] as const;
export const CONFIRM_CHOICES = ["auto", "bottom", "right"] as const;

export const padGlyphs = kept<GlyphChoice>("hoard-pad-glyphs", "auto", GLYPH_CHOICES);
export const padConfirm = kept<ConfirmChoice>("hoard-pad-confirm", "auto", CONFIRM_CHOICES);

/** The controller as the user says it is, or as detected when they leave it
 *  to us. Picking Nintendo's labels says the controller is a Nintendo one,
 *  even one that reports itself as something else. */
export function familyFor(glyphs: GlyphChoice, detected: PadFamily): PadFamily {
  return glyphs === "auto" ? detected : glyphs;
}

/** Whether the right face button confirms on a controller of `family`. Left
 *  to itself, a Nintendo controller confirms with its right button, the one
 *  labelled A; every other one with the bottom button. */
export function confirmsRight(choice: ConfirmChoice, family: PadFamily): boolean {
  return choice === "right" || (choice === "auto" && family === "nintendo");
}
