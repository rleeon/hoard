import { card, getGuide } from '$lib/server/guides';
import { DEFAULT_LOCALE, isLocale, type Locale } from '$lib/i18n/locales';

export { localeEntries as entries } from '$lib/i18n/entries';

// The "Guides" section closing the home. Three guides picked by hand, the
// ones Search Console shows people already land on, so the home passes its
// weight to them; titles and blurbs come from each guide's own frontmatter,
// which keeps this in step with the guide in every language.
const PICKS = ['game-save-sync-comparison', 'steam-cloud-alternative', 'back-up-emulator-saves'];

export const load = ({ params }) => {
  const lang: Locale = isLocale(params.lang) ? (params.lang as Locale) : DEFAULT_LOCALE;
  return {
    guides: PICKS.map((s) => getGuide(s, lang))
      .filter((g) => g !== null)
      .map(card)
  };
};
