<script lang="ts">
  import { _, locale } from 'svelte-i18n';
  import Seo from '$lib/components/Seo.svelte';
  import { localeHref } from '$lib/i18n/href';
  import { reveal } from '$lib/actions/reveal';
  import type { GuideCard } from '$lib/server/guides';
  import { DEFAULT_LOCALE, isLocale, SITE_URL, withLocale, type Locale } from '$lib/i18n/locales';
  import { ArrowRight } from 'lucide-svelte';

  const active = $derived<Locale>(isLocale($locale) ? ($locale as Locale) : DEFAULT_LOCALE);
  let { data }: { data: { guides: GuideCard[] } } = $props();
  const guides = $derived(data.guides);

  // ItemList structured data so search engines see the guide collection.
  const listLd = $derived(
    `<script type="application/ld+json">${JSON.stringify({
      '@context': 'https://schema.org',
      '@type': 'ItemList',
      name: $_('seo.guides.title'),
      itemListElement: guides.map((g, i) => ({
        '@type': 'ListItem',
        position: i + 1,
        url: SITE_URL + withLocale(`/guides/${g.slug}`, active),
        name: g.title
      }))
    }).replace(/</g, '\\u003c')}<\/script>`
  );
</script>

<Seo path="/guides" key="guides" />
<svelte:head>
  {@html listLd}
</svelte:head>

<section class="mx-auto max-w-3xl px-4 pb-16 pt-16 sm:px-6 sm:pb-24 sm:pt-24 2xl:pt-12">
  <header use:reveal class="reveal">
    <h1 class="font-display text-4xl font-semibold tracking-tight text-ink sm:text-5xl">
      {$_('guides.index_heading')}
    </h1>
    <p class="mt-4 max-w-2xl text-lg leading-relaxed text-ink-soft">
      {$_('guides.index_intro')}
    </p>
  </header>

  <a
    href={$localeHref('/saves')}
    use:reveal
    class="reveal glow group mt-12 block rounded-xl border border-emerald-800/80 bg-black p-5 ring-focus transition-colors hover:border-emerald-600"
  >
    <div class="flex items-start justify-between gap-4">
      <div>
        <h2 class="font-display text-lg font-semibold text-ink">{$_('guides.saves_card_title')}</h2>
        <p class="mt-1.5 text-sm leading-relaxed text-ink-soft">{$_('guides.saves_card_text')}</p>
      </div>
      <ArrowRight
        class="mt-1 h-5 w-5 shrink-0 text-ink-faint transition-transform group-hover:translate-x-0.5 group-hover:text-ink"
      />
    </div>
  </a>

  <ul class="mt-4 space-y-4">
    {#each guides as g (g.slug)}
      <li use:reveal class="reveal">
        <a
          href={$localeHref(`/guides/${g.slug}`)}
          class="glow group block rounded-xl border p-5 ring-focus transition-colors {g.featured
            ? 'border-emerald-800/80 bg-black hover:border-emerald-600'
            : 'border-white/[0.08] bg-black hover:border-white/20'}"
        >
          <div class="flex items-start justify-between gap-4">
            <div>
              <h2 class="font-display text-lg font-semibold text-ink">{g.title}</h2>
              <p class="mt-1.5 text-sm leading-relaxed text-ink-soft">{g.description}</p>
            </div>
            <ArrowRight
              class="mt-1 h-5 w-5 shrink-0 text-ink-faint transition-transform group-hover:translate-x-0.5 group-hover:text-ink"
            />
          </div>
        </a>
      </li>
    {/each}
  </ul>
</section>
