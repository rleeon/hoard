<script lang="ts">
  import { _ } from 'svelte-i18n';
  import { reveal } from '$lib/actions/reveal';
  import { localeHref } from '$lib/i18n/href';
  import type { GuideCard } from '$lib/server/guides';
  import { ArrowRight } from 'lucide-svelte';

  let { guides }: { guides: GuideCard[] } = $props();
</script>

<section class="border-t border-line">
  <div class="mx-auto max-w-6xl px-4 py-20 sm:px-6">
    <div class="reveal flex flex-wrap items-end justify-between gap-4" use:reveal>
      <div>
        <p class="kicker">{$_('homeguides.kicker')}</p>
        <h2 class="mt-3 text-balance text-3xl font-semibold text-ink sm:text-4xl">
          {$_('homeguides.title')}
        </h2>
      </div>
      <a
        href={$localeHref('/guides')}
        class="link-underline inline-flex items-center gap-1.5 text-sm font-medium text-ink ring-focus hover:text-white"
      >
        {$_('guides.back')}
        <ArrowRight class="h-4 w-4" />
      </a>
    </div>

    <ul class="mt-10 grid gap-4 md:grid-cols-3">
      {#each guides as g, i (g.slug)}
        <li class="reveal" use:reveal={{ delay: i * 80 }}>
          <a
            href={$localeHref(`/guides/${g.slug}`)}
            class="group flex h-full flex-col rounded-3xl border border-white/[0.08] bg-black p-6 ring-focus transition-colors hover:border-white/20"
          >
            <p class="font-display text-lg font-semibold text-ink">{g.title}</p>
            <p class="mt-2 flex-1 text-sm leading-relaxed text-ink-soft">{g.description}</p>
            <ArrowRight
              class="mt-4 h-4 w-4 text-ink-faint transition-transform group-hover:translate-x-0.5 group-hover:text-ink"
            />
          </a>
        </li>
      {/each}
    </ul>
  </div>
</section>
