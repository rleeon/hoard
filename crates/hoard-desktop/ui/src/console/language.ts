/**
 * Picking the app's language (21-12-2026, his picks B and D together): the row
 * on top of Settings › General and the bar's language button. Both read the
 * app's language and both pick through here, so changing one changes the other.
 */
import { setLocale, supportedLocales } from "../lib/i18n";
import { hydratePrefs } from "../lib/stores/prefs";
import { toastError } from "../lib/stores/toasts";
import { intlLocale } from "../lib/utils/format";
import { errorText } from "./settings/prefs";

/** Each language by its own name, in the app's order. */
export const LANGUAGES = supportedLocales;

/** The language the app speaks now, as one of `LANGUAGES`' codes. */
export function current(tag: string | null | undefined): string {
  return (tag ?? "en").slice(0, 2).toLowerCase();
}

export async function pickLanguage(code: string, source: string): Promise<void> {
  try {
    await setLocale(code, source);
    await hydratePrefs();
  } catch (e) {
    toastError(errorText(e));
  }
}

/** A language's name in the one on screen ("Inglés" while in Spanish), for
 *  whoever cannot read its own name. `null` for the language on screen: its
 *  own name already says it. */
export function nameHere(code: string, tag: string | null | undefined): string | null {
  const here = current(tag);
  if (code === here) return null;
  try {
    const name = new Intl.DisplayNames([intlLocale(here)], { type: "language" }).of(code);
    return name ? name.charAt(0).toLocaleUpperCase(intlLocale(here)) + name.slice(1) : null;
  } catch {
    return null;
  }
}
