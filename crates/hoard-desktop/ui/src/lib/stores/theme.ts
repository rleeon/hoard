/**
 * The accent, "the gem".
 *
 * The console wears one look: the emerald gem, as the stylesheet paints it.
 * The gem picker, the hue wheel and the seasonal modes (Halloween, Christmas)
 * are gone (Dec 2026); what stays is the gem list, which the Wrapped card
 * still offers for its own colour.
 */
import { readable } from "svelte/store";

/** The app's gem: always the default one. Kept as a store because the Wrapped
 *  card follows "the app's gem" when it has none of its own. */
export const accentHue = readable<number | null>(null);

/**
 * The emerald scale's stops, lightness and chroma, for drawing any gem on the
 * black the same way the default one sits on it. The Wrapped card builds its
 * palette from these.
 */
export const ACCENT_STOPS: [string, number, number][] = [
  ["--color-emerald-50", 0.95, 0.04],
  ["--color-emerald-100", 0.89, 0.09],
  ["--color-emerald-200", 0.82, 0.13],
  ["--color-emerald-300", 0.75, 0.15],
  ["--color-emerald-400", 0.7, 0.16],
  ["--color-emerald-500", 0.64, 0.15],
  ["--color-emerald-600", 0.58, 0.16],
  ["--color-emerald-700", 0.5, 0.15],
  ["--color-emerald-800", 0.44, 0.13],
  ["--color-emerald-900", 0.37, 0.1],
  ["--color-emerald-950", 0.27, 0.06],
];

/** The gems the Wrapped card offers. Emerald is `null`: the default gem. */
export type Gem = { id: string; hue: number | null; labelKey: string };

export const gems: Gem[] = [
  { id: "emerald", hue: null, labelKey: "settings.gem_emerald" },
  { id: "citrine", hue: 100, labelKey: "settings.gem_citrine" },
  { id: "amber", hue: 70, labelKey: "settings.gem_amber" },
  { id: "ruby", hue: 20, labelKey: "settings.gem_ruby" },
  { id: "amethyst", hue: 305, labelKey: "settings.gem_amethyst" },
  { id: "sapphire", hue: 265, labelKey: "settings.gem_sapphire" },
  { id: "aquamarine", hue: 205, labelKey: "settings.gem_aquamarine" },
];

/** The default gem's hue, for drawing it when the choice is `null`. Matches
 *  the `--logo-gem-*` defaults in `app.css`, i.e. what the default gem paints. */
export const DEFAULT_GEM_HUE = 161;

/** Which gem a stored hue corresponds to, or `null` when it's a custom hue.
 *  Drives the selected ring. */
export function gemFor(hue: number | null): Gem | null {
  return gems.find((g) => g.hue === hue) ?? null;
}

// Every key the picker and the seasonal modes ever stored. Cleared once, so a
// gem or a pumpkin picked before has nothing left to come back from.
const OLD_KEYS = ["hoard-accent-hue", "hoard-special-mode", "hoard-special-mode-id"];

/** Called before mount: drops what an older build stored. */
export function initAccent(): void {
  try {
    for (const k of OLD_KEYS) localStorage.removeItem(k);
  } catch {
    /* best-effort */
  }
}
