import { marked, type Tokens } from 'marked';
import { LOCALES, DEFAULT_LOCALE, type Locale } from '$lib/i18n/locales';
import type { Platform } from '$lib/platform';
import {
  GAMES_PUBLISHED,
  GAMES_UPDATED,
  GAME_RELATED,
  gameBySlug,
  gameMarkdown,
  gameSlugs
} from './saves';

/**
 * File-based guide content. Each guide is a folder under `content/<slug>/` with
 * one Markdown file per locale (`en.md`, `es.md`, …). Frontmatter carries the
 * title/description/order; the body is rendered to HTML at build time. Routing
 * uses a fixed `/guides/<slug>` segment in every language, what ranks is the
 * localized title/H1/body + hreflang, not a translated URL, so adding a guide
 * is just dropping 8 Markdown files in, no routing changes.
 */

export type GuideMeta = {
  slug: string;
  title: string;
  description: string;
  /** Lower sorts first in the index. */
  order: number;
  /** Highlighted with an "important" badge in the index. */
  featured: boolean;
  /** ISO date of first publication (read from `en.md`); feeds JSON-LD datePublished. */
  published: string;
  /** ISO date of the last meaningful edit; feeds JSON-LD + sitemap. */
  updated: string;
  /** Hand-picked slugs shown under "Related guides" (read from `en.md`). */
  related: string[];
};

/** One question/answer pair lifted out of a guide body, for FAQPage JSON-LD. */
export type Faq = { question: string; answer: string };

export type Guide = GuideMeta & {
  html: string;
  faq: Faq[];
  markdown: string;
  /** Per-game pages only: the save folder on each system, to copy. Hand-written
   *  ones name it in `en.md` as `path_windows`, `path_linux` and `path_macos`. */
  paths?: Partial<Record<Platform, string>>;
};

marked.setOptions({ gfm: true, breaks: false });

// Per-render map so duplicate headings in one guide get `-2`, `-3` suffixes
// while separate guides stay independent.
let headingCounts = new Map<string, number>();

function slugifyHeading(text: string): string {
  const base = text
    .replace(/<[^>]*>/g, '')
    .normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-+|-+$/g, '');
  const key = base || 'section';
  const n = (headingCounts.get(key) ?? 0) + 1;
  headingCounts.set(key, n);
  return n === 1 ? key : `${key}-${n}`;
}

function renderMarkdown(src: string): string {
  headingCounts = new Map();
  return marked.parse(src) as string;
}

// XSS hardening for the guide HTML that ends up in `{@html}`. Guides are
// authored in-repo, but a content PR (or an external contributor) could smuggle
// script three ways through Markdown: raw HTML blocks/inline tags
// (`<script>`, `<img onerror=…>`), or dangerous URL schemes
// (`javascript:`/`data:`/`vbscript:`) in links and images. `walkTokens` runs
// before rendering, so we neutralize those tokens in place: drop raw HTML
// entirely and rewrite any unsafe link/image URL to a harmless anchor. Pure-JS
// and isomorphic, it holds at prerender (Node) and on client navigation, with
// no extra runtime dependency (jsdom-based sanitizers break the SSR build).
// A lone leading `/` is a path on this site; `//host` and `/\host` are
// another site with the scheme left out, so they fail like any other.
const SAFE_URL = /^(?:https?:|mailto:|tel:|#|\/(?![/\\])|\.\/|\.\.\/)/i;

marked.use({
  walkTokens(token) {
    if (token.type === 'html') {
      // Both block-level and inline raw-HTML tokens land here; the default
      // renderer emits `token.text` verbatim, so blanking it strips the HTML.
      (token as Tokens.HTML).text = '';
    } else if (token.type === 'link' || token.type === 'image') {
      const t = token as Tokens.Link | Tokens.Image;
      if (!t.href || !SAFE_URL.test(t.href.trim())) t.href = '#';
    }
  },
  renderer: {
    heading({ tokens, depth }) {
      const inner = this.parser.parseInline(tokens);
      if (depth === 2 || depth === 3) {
        const id = slugifyHeading(inner);
        return `<h${depth} id="${id}">${inner}</h${depth}>\n`;
      }
      return `<h${depth}>${inner}</h${depth}>\n`;
    }
  }
});

const raw = import.meta.glob('../guides/content/*/*.md', {
  query: '?raw',
  import: 'default',
  eager: true
}) as Record<string, string>;

/** Minimal `key: value` frontmatter parser (no YAML dep, no Buffer). */
function split(src: string): { meta: Record<string, string>; body: string } {
  const m = src.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
  if (!m) return { meta: {}, body: src };
  const meta: Record<string, string> = {};
  for (const line of m[1].split(/\r?\n/)) {
    const i = line.indexOf(':');
    if (i === -1) continue;
    const k = line.slice(0, i).trim();
    let v = line.slice(i + 1).trim();
    if (
      (v.startsWith('"') && v.endsWith('"')) ||
      (v.startsWith("'") && v.endsWith("'"))
    )
      v = v.slice(1, -1);
    meta[k] = v;
  }
  return { meta, body: m[2] };
}

/** Strip the inline Markdown a heading may carry, for JSON-LD plain text. */
const plain = (s: string) =>
  s
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[*_`]/g, '')
    .trim();

/**
 * Pull the Q/A pairs out of a guide body. Authoring convention: an
 * `<!-- faq -->` marker, then one `###` heading per question with its answer
 * below, up to the next `##`. The marker is what anchors this instead of a
 * heading title, because the titles are translated in eight files; and it never
 * renders, since `walkTokens` blanks raw HTML. The section deliberately stays
 * in the body: FAQPage requires the same text to be visible on the page.
 */
function extractFaq(body: string): Faq[] {
  const start = body.indexOf('<!-- faq -->');
  if (start === -1) return [];
  return body
    .slice(start)
    .split(/^###[ \t]+/m)
    .slice(1)
    .map((chunk) => {
      const nl = chunk.indexOf('\n');
      const question = plain(nl === -1 ? chunk : chunk.slice(0, nl));
      const rest = nl === -1 ? '' : chunk.slice(nl + 1);
      // A later `##` section is no longer part of the FAQ.
      const answer = rest.split(/^##[ \t]/m)[0].trim();
      return { question, answer: answer ? (marked.parse(answer) as string) : '' };
    })
    .filter((f) => f.question && f.answer);
}

// registry[slug][locale] = Guide
const registry: Record<string, Partial<Record<Locale, Guide>>> = {};

for (const [path, src] of Object.entries(raw)) {
  const m = path.match(/\/content\/([^/]+)\/([^/]+)\.md$/);
  if (!m) continue;
  const [, slug, lang] = m;
  if (!(LOCALES as readonly string[]).includes(lang)) continue;
  const { meta, body } = split(src);
  const trimmed = body.trim();
  (registry[slug] ??= {})[lang as Locale] = {
    slug,
    title: meta.title ?? slug,
    description: meta.description ?? '',
    order: Number(meta.order ?? 999),
    featured: meta.featured === 'true',
    published: meta.published ?? '',
    updated: meta.updated ?? '',
    related: (meta.related ?? '')
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean),
    // Hardened by the `walkTokens` hook above (raw HTML dropped, unsafe URL
    // schemes neutralized) before it reaches `{@html}`.
    html: renderMarkdown(trimmed),
    faq: extractFaq(body),
    markdown: trimmed
  };
}

// The folders are the same in every language, so they live once in `en.md` too.
for (const [path, src] of Object.entries(raw)) {
  const slug = path.match(/\/content\/([^/]+)\/en\.md$/)?.[1];
  if (!slug) continue;
  const { meta } = split(src);
  const paths: Guide['paths'] = {};
  for (const os of ['windows', 'linux', 'macos'] as const) {
    if (meta[`path_${os}`]) paths[os] = meta[`path_${os}`];
  }
  if (!Object.keys(paths).length) continue;
  for (const g of Object.values(registry[slug])) g.paths = paths;
}

// `published` lives once in `en.md`, the same way `related` does, so localized
// files inherit the original publish date without repeating it eight times.
for (const byLang of Object.values(registry)) {
  const pub = byLang[DEFAULT_LOCALE]?.published ?? '';
  if (!pub) continue;
  for (const g of Object.values(byLang)) {
    if (g && !g.published) g.published = pub;
  }
}

// The generated per-game pages live outside `registry` on purpose: there are
// hundreds of them in eight languages, and rendering them all at import time
// would run on every client that opens any guide. They are built on first ask
// and cached instead, and `listGuides` never sees them, so the index page and
// llms.txt stay the hand-written set.
const generated = new Map<string, Guide>();

function gameGuide(slug: string, locale: Locale): Guide | null {
  const game = gameBySlug(slug);
  if (!game) return null;
  const key = `${locale}/${slug}`;
  let guide = generated.get(key);
  if (!guide) {
    const { title, description, body, paths } = gameMarkdown(game, locale);
    guide = {
      slug,
      title,
      description,
      order: 1000,
      featured: false,
      published: game.p ?? GAMES_PUBLISHED,
      updated: game.p && game.p > GAMES_UPDATED ? game.p : GAMES_UPDATED,
      related: GAME_RELATED,
      html: renderMarkdown(body),
      faq: extractFaq(body),
      markdown: body,
      paths
    };
    generated.set(key, guide);
  }
  return guide;
}

/** Resolve a guide for a locale, falling back to English if untranslated. */
export function getGuide(slug: string, locale: Locale): Guide | null {
  const byLang = registry[slug];
  if (!byLang) return gameGuide(slug, locale);
  return byLang[locale] ?? byLang[DEFAULT_LOCALE] ?? null;
}

/** Index listing for a locale (with English fallback), sorted by `order`. */
export function listGuides(locale: Locale): GuideMeta[] {
  return Object.keys(registry)
    .map((slug) => getGuide(slug, locale))
    .filter((g): g is Guide => g !== null)
    .sort((a, b) => a.order - b.order || a.title.localeCompare(b.title));
}

/**
 * The guides listed under "Related guides", localized. The pick lives only in
 * the English file so eight copies of the same list can't drift apart; an
 * unknown slug is skipped rather than rendered as a dead link.
 */
export function relatedGuides(slug: string, locale: Locale): GuideMeta[] {
  const picks = registry[slug]?.[DEFAULT_LOCALE]?.related ?? (gameBySlug(slug) ? GAME_RELATED : []);
  return picks
    .filter((s) => s !== slug)
    .map((s) => getGuide(s, locale))
    .filter((g): g is Guide => g !== null);
}

/** Every guide slug, generated ones included (for prerender entries and the sitemap). */
export function guideSlugs(): string[] {
  return [...Object.keys(registry), ...gameSlugs()];
}

/** What a link to a guide needs. Keeps bodies out of the pages that only list them. */
export type GuideCard = Pick<GuideMeta, 'slug' | 'title' | 'description' | 'featured'>;
export const card = ({ slug, title, description, featured }: GuideMeta): GuideCard => ({
  slug,
  title,
  description,
  featured
});
