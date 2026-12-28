import { card, listGuides } from '$lib/server/guides';
import { DEFAULT_LOCALE, isLocale, type Locale } from '$lib/i18n/locales';

export { localeEntries as entries } from '$lib/i18n/entries';

export const load = ({ params }) => {
  const lang: Locale = isLocale(params.lang) ? (params.lang as Locale) : DEFAULT_LOCALE;
  return { guides: listGuides(lang).map(card) };
};
