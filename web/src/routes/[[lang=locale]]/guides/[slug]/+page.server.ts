import { error } from '@sveltejs/kit';
import { card, getGuide, guideSlugs, relatedGuides } from '$lib/server/guides';
import { DEFAULT_LOCALE, LOCALES, isLocale, type Locale } from '$lib/i18n/locales';

// A server load on purpose. The guide engine holds every guide in eight
// languages; from a universal `+page.ts` all of it (848 KB compressed) went to
// each reader's browser and was parsed there to draw a single page.
export const load = ({ params }) => {
  const lang: Locale = isLocale(params.lang) ? (params.lang as Locale) : DEFAULT_LOCALE;
  const found = getGuide(params.slug, lang);
  if (!found) throw error(404, 'Guide not found');
  // The Markdown source only feeds llms-full.txt.
  const { markdown: _source, ...guide } = found;
  return { guide, related: relatedGuides(params.slug, lang).map(card) };
};

/**
 * Enumerate every (locale × slug) combo so each guide is prerendered in all 8
 * languages. Each slug is emitted at the bare path (English, no `lang`) AND
 * under every locale prefix, including `/en/...`, an explicit alias of the
 * bare English guide.
 */
export const entries = () =>
  guideSlugs().flatMap((slug) => [{ slug }, ...LOCALES.map((lang) => ({ lang, slug }))]);
