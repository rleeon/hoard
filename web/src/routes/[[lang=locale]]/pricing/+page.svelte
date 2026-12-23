<script lang="ts">
  import { _, locale } from 'svelte-i18n';
  import Seo from '$lib/components/Seo.svelte';
  import Button from '$lib/components/Button.svelte';
  import { PLANS, formatPlanQuota, formatMaxSaveSize, formatMaxSaveSizeRange } from '$lib/plans';
  import { FUNDING } from '$lib/funding';
  import type { BillingCycle, PlanId } from '$lib/types';
  import { goto } from '$app/navigation';
  import { reveal } from '$lib/actions/reveal';
  import { localeHref } from '$lib/i18n/href';
  import { Check, HelpCircle, Minus, Receipt, Unlock } from 'lucide-svelte';

  let cycle = $state<BillingCycle>('monthly');

  function choose(plan: PlanId) {
    if (plan === 'free') {
      goto($localeHref('/download'));
      return;
    }
    goto(`/checkout?plan=${plan}&cycle=${cycle}`);
  }

  const proPrice = $derived(
    cycle === 'monthly'
      ? PLANS.pro.priceMonthly
      : cycle === 'yearly'
        ? PLANS.pro.priceYearly
        : PLANS.pro.priceOnce
  );
  const proPriceLabel = $derived(
    `${proPrice.toLocaleString($locale ?? undefined, { minimumFractionDigits: 2 })} €`
  );
  const proSuffix = $derived(
    cycle === 'monthly'
      ? $_('pricing.per_month')
      : cycle === 'yearly'
        ? $_('pricing.per_year')
        : $_('pricing.per_once')
  );
  const proBilled = $derived(
    cycle === 'monthly'
      ? $_('pricing.billed_monthly')
      : cycle === 'yearly'
        ? $_('pricing.billed_yearly')
        : $_('pricing.billed_once')
  );

  // Every paying customer so far paid because one of their games was over the
  // per-game cap and Free could not sync it whole, so the page leads with that.
  const sizes = $derived({
    perSave: formatMaxSaveSize('free', $locale),
    total: formatPlanQuota('free', $locale),
    proPerSave: formatMaxSaveSize('pro', $locale),
    proTotal: formatPlanQuota('pro', $locale)
  });

  const money = $derived({
    perUser: FUNDING.perUserEur.toLocaleString($locale ?? undefined, {
      style: 'currency',
      currency: 'EUR',
      maximumFractionDigits: 4
    }),
    covers: FUNDING.proCoversFree.join('–'),
    price: PLANS.pro.priceMonthly.toLocaleString($locale ?? undefined, { style: 'currency', currency: 'EUR' })
  });

  // The bands answer the only question a visitor really has: how many of my
  // games fit for free. They are stated in save sizes, never in versions, since
  // only a save's first copy is stored whole and the deltas after it are small.
  // The counts sit under the plain arithmetic (2 GB / 50 MB is 40) to leave room
  // for the history those games accumulate.
  const bands = $derived([
    {
      label: $_('pricing.band_small_label'),
      note: $_('pricing.band_small_note'),
      verdict: $_('pricing.band_small_verdict'),
      pro: false
    },
    {
      label: $_('pricing.band_mid_label'),
      note: $_('pricing.band_mid_note'),
      verdict: $_('pricing.band_mid_verdict'),
      pro: false
    },
    {
      label: $_('pricing.band_big_label'),
      note: $_('pricing.band_big_note', { values: sizes }),
      verdict: $_('pricing.band_big_verdict'),
      pro: true
    }
  ]);

  type Cell = string | boolean;
  const rows: { label: string; proTip?: string; free: Cell; pro: Cell }[] = $derived([
    { label: $_('pricing.row_storage'), free: formatPlanQuota('free', $locale), pro: formatPlanQuota('pro', $locale) },
    {
      label: $_('pricing.row_save_size'),
      // Stated as a range on Free: the cap is the user's to move from the app,
      // and the number that decides whether their one big game syncs is the
      // top of it, not the default.
      free: formatMaxSaveSizeRange('free', $locale),
      pro: formatMaxSaveSize('pro', $locale)
    },
    {
      label: $_('pricing.row_devices'),
      proTip: $_('pricing.devices_tip'),
      free: '3',
      pro: $_('pricing.val_unlimited')
    },
    { label: $_('pricing.row_history'), free: true, pro: true },
    { label: $_('pricing.row_sync'), free: true, pro: true },
    { label: $_('pricing.row_export'), free: true, pro: true },
    { label: $_('pricing.compare_selfhost'), free: true, pro: true }
  ]);

  const notes = [
    { icon: Unlock, title: 'pricing.note_cancel_title', body: 'pricing.note_cancel_body' },
    { icon: Receipt, title: 'pricing.note_mor_title', body: 'pricing.note_mor_body' },
    { icon: Check, title: 'pricing.note_lockin_title', body: 'pricing.note_lockin_body' }
  ];
</script>

<Seo path="/pricing" key="pricing" />

<section class="mx-auto max-w-4xl px-4 pb-16 pt-16 sm:px-6 sm:pb-24 sm:pt-24 2xl:pt-12">
  <div class="reveal text-center" use:reveal>
    <h1 class="text-balance text-4xl font-semibold text-ink sm:text-5xl">{$_('pricing.title')}</h1>
    <p class="mx-auto mt-4 max-w-2xl text-pretty text-lg leading-relaxed text-ink-soft">
      {$_('pricing.subtitle', { values: sizes })}
    </p>
  </div>

  <!-- How many of your games fit -->
  <div class="reveal mt-10 overflow-hidden rounded-2xl border border-line" use:reveal>
    {#each bands as b, i (b.label)}
      <div
        class="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-2 px-6 py-5 {i > 0
          ? 'border-t border-line'
          : ''} bg-bg"
      >
        <div class="min-w-0">
          <p class="font-mono text-sm text-ink">{b.label}</p>
          <p class="mt-1 text-xs text-ink-faint">{b.note}</p>
        </div>
        <span class="shrink-0 text-sm {b.pro ? 'font-semibold text-emerald-500' : 'text-ink-soft'}"
          >{b.verdict}</span
        >
      </div>
    {/each}
  </div>
  <p class="mx-auto mt-4 max-w-2xl text-center text-sm leading-relaxed text-ink-faint">
    {$_('pricing.bands_note')}
  </p>

  <!-- Billing cycle, centred on the table as a whole, with the "2 months free"
       note underneath. Both yearly options earn it: the pass costs the same as
       a year of subscription. -->
  <div class="reveal mb-6 mt-14 flex flex-col items-center gap-2" use:reveal>
    <div class="inline-flex rounded-full border border-white/10 bg-black p-1">
      <button
        class="glow pop-self rounded-full px-3 py-1.5 text-sm transition-colors sm:px-4 {cycle === 'monthly'
          ? 'bg-white/10 text-ink'
          : 'text-ink-soft hover:text-ink'}"
        onclick={() => (cycle = 'monthly')}>{$_('pricing.toggle_monthly')}</button
      >
      <button
        class="glow pop-self rounded-full px-3 py-1.5 text-sm transition-colors sm:px-4 {cycle === 'yearly'
          ? 'bg-white/10 text-ink'
          : 'text-ink-soft hover:text-ink'}"
        onclick={() => (cycle = 'yearly')}>{$_('pricing.toggle_yearly')}</button
      >
      <button
        class="glow pop-self rounded-full px-3 py-1.5 text-sm transition-colors sm:px-4 {cycle === 'once'
          ? 'bg-white/10 text-ink'
          : 'text-ink-soft hover:text-ink'}"
        onclick={() => (cycle = 'once')}>{$_('pricing.toggle_once')}</button
      >
    </div>
    <span
      class="pointer-events-none whitespace-nowrap font-mono text-[11px] text-emerald-500 transition-opacity"
      style="opacity: {cycle === 'monthly' ? 0.5 : 1}">{$_('pricing.yearly_badge')}</span
    >
  </div>

  <!-- Comparison. The Pro column is a run of bordered cells, not a background
       panel with cells drawn over it, so nothing can eat its right edge. -->
  <!-- Three columns need room, so below `sm` the plans stack as two cards
       instead. The old page did the same; rewriting it I dropped the phone half
       and the Pro column ran off the screen. -->
  <div class="hidden grid-cols-[1.5fr_1fr_1.2fr] overflow-hidden rounded-2xl border border-line sm:grid">
    <div class="border-b border-line p-5"></div>
    <div class="flex flex-col gap-2 border-b border-l border-line p-5 text-center">
      <h2 class="font-display text-lg font-semibold text-ink">Free</h2>
      <p class="font-mono text-2xl text-ink">0 €</p>
      <p class="text-xs text-ink-faint">{$_('pricing.free_forever')}</p>
      <div class="mt-auto pt-3">
        <Button variant="primary" full onclick={() => choose('free')}>
          {$_('pricing.cta_download_free')}
        </Button>
      </div>
    </div>
    <div class="flex flex-col gap-2 border-b border-l border-emerald-800/80 bg-bg p-5 text-center">
      <h2 class="font-display text-lg font-semibold text-ink">Pro</h2>
      <p class="font-mono text-2xl text-ink">
        {proPriceLabel}<span class="text-sm text-ink-faint">{proSuffix}</span>
      </p>
      <p class="text-xs text-ink-faint">
        {proBilled}
      </p>
      <p class="relative flex items-center justify-center gap-1 text-xs text-ink-faint">
        {$_('pricing.tax_note')}
        <span class="group inline-flex">
          <HelpCircle class="h-3.5 w-3.5 cursor-help text-ink-faint" />
          <span
            class="pointer-events-none absolute left-1/2 top-6 z-20 w-56 -translate-x-1/2 rounded-lg border border-line bg-bg p-3 text-left font-sans text-xs leading-relaxed text-ink-soft opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
            >{$_('pricing.tax_tip')}</span
          >
        </span>
      </p>
      <div class="mt-auto pt-3">
        <Button variant="primary" full onclick={() => choose('pro')}>
          {$_('pricing.cta_buy_pro')}
        </Button>
      </div>
    </div>

    {#each rows as r (r.label)}
      <div class="flex items-center border-t border-line px-5 py-3.5 text-sm text-ink-soft">
        {r.label}
      </div>
      <div
        class="grid place-items-center border-l border-t border-line px-5 py-3.5 font-mono text-sm text-ink-soft"
      >
        {#if typeof r.free === 'boolean'}
          {#if r.free}<Check class="h-4 w-4 text-ink" />{:else}<Minus
              class="h-4 w-4 text-ink-faint"
            />{/if}
        {:else}{r.free}{/if}
      </div>
      <div
        class="relative flex items-center justify-center gap-1.5 border-l border-t border-emerald-800/80 bg-bg px-5 py-3.5 font-mono text-sm text-ink"
      >
        {#if typeof r.pro === 'boolean'}
          {#if r.pro}<Check class="h-4 w-4" />{:else}<Minus class="h-4 w-4 text-ink-faint" />{/if}
        {:else}{r.pro}{/if}
        {#if r.proTip}
          <!-- Anchored right and opening downwards so the table's rounded clip
               does not cut it off, which is what happened on the label side. -->
          <span class="group inline-flex">
            <HelpCircle class="h-3.5 w-3.5 cursor-help text-ink-faint" />
            <span
              class="pointer-events-none absolute right-3 top-10 z-20 w-60 rounded-lg border border-line bg-bg p-3 text-left font-sans text-xs leading-relaxed text-ink-soft opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
              >{r.proTip}</span
            >
          </span>
        {/if}
      </div>
    {/each}
  </div>

  <div class="grid gap-5 sm:hidden">
    <div class="rounded-3xl border border-white/[0.08] bg-black p-6">
      <h2 class="font-display text-lg font-semibold text-ink">Free</h2>
      <p class="mt-1 font-mono text-2xl text-ink">0 €</p>
      <p class="text-xs text-ink-faint">{$_('pricing.free_forever')}</p>
      <div class="mt-5">
        <Button variant="primary" full onclick={() => choose('free')}>
          {$_('pricing.cta_download_free')}
        </Button>
      </div>
      <dl class="mt-6 space-y-2.5 text-sm">
        {#each rows as r (r.label)}
          <div class="flex items-center justify-between gap-4 border-t border-line pt-2.5">
            <dt class="text-ink-soft">{r.label}</dt>
            <dd class="font-mono text-ink">
              {#if typeof r.free === 'boolean'}
                {#if r.free}<Check class="h-4 w-4 text-ink" />{:else}<Minus
                    class="h-4 w-4 text-ink-faint"
                  />{/if}
              {:else}{r.free}{/if}
            </dd>
          </div>
        {/each}
      </dl>
    </div>

    <div class="rounded-3xl border border-emerald-800/80 bg-black p-6">
      <h2 class="font-display text-lg font-semibold text-ink">Pro</h2>
      <p class="mt-1 font-mono text-2xl text-ink">
        {proPriceLabel}<span class="text-sm text-ink-faint">{proSuffix}</span>
      </p>
      <p class="text-xs text-ink-faint">
        {proBilled}
      </p>
      <p class="relative flex items-center justify-center gap-1 text-xs text-ink-faint">
        {$_('pricing.tax_note')}
        <span class="group inline-flex">
          <HelpCircle class="h-3.5 w-3.5 cursor-help text-ink-faint" />
          <span
            class="pointer-events-none absolute left-1/2 top-6 z-20 w-56 -translate-x-1/2 rounded-lg border border-line bg-bg p-3 text-left font-sans text-xs leading-relaxed text-ink-soft opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
            >{$_('pricing.tax_tip')}</span
          >
        </span>
      </p>
      <div class="mt-5">
        <Button variant="primary" full onclick={() => choose('pro')}>
          {$_('pricing.cta_buy_pro')}
        </Button>
      </div>
      <dl class="mt-6 space-y-2.5 text-sm">
        {#each rows as r (r.label)}
          <div class="flex items-center justify-between gap-4 border-t border-white/[0.08] pt-2.5">
            <dt class="text-ink-soft">{r.label}</dt>
            <dd class="text-right font-mono text-ink">
              {#if typeof r.pro === 'boolean'}
                {#if r.pro}<Check class="ml-auto h-4 w-4" />{:else}<Minus
                    class="ml-auto h-4 w-4 text-ink-faint"
                  />{/if}
              {:else}{r.pro}{/if}
            </dd>
          </div>
        {/each}
      </dl>
      <p class="mt-4 text-xs leading-relaxed text-ink-faint">{$_('pricing.devices_tip')}</p>
    </div>
  </div>

  <!-- Where the money goes. The figures come from FUNDING.md through
       $lib/funding, never from the locale files. -->
  <div class="reveal mt-14 rounded-3xl border border-line bg-black p-6 sm:p-8" use:reveal>
    <h2 class="font-display text-2xl font-semibold text-ink sm:text-3xl">{$_('pricing.money_title')}</h2>
    <p class="mt-3 max-w-3xl text-pretty leading-relaxed text-ink-soft">{$_('pricing.money_lead')}</p>

    <dl class="mt-6 grid gap-px overflow-hidden rounded-2xl border border-line bg-line sm:grid-cols-2">
      <div class="bg-black p-5">
        <dt class="text-xs leading-relaxed text-ink-faint">{$_('pricing.money_per_user')}</dt>
        <dd class="mt-2 font-mono text-2xl text-ink">{money.perUser}</dd>
      </div>
      <div class="bg-black p-5">
        <dt class="text-xs leading-relaxed text-ink-faint">{$_('pricing.money_covers')}</dt>
        <dd class="mt-2 font-mono text-2xl text-ink">{money.covers}</dd>
        <dd class="mt-2 text-xs leading-relaxed text-ink-faint">{$_('pricing.money_covers_note')}</dd>
      </div>
    </dl>

    <p class="mt-6 max-w-3xl text-pretty leading-relaxed text-ink-soft">{$_('pricing.money_donations')}</p>
    <p class="mt-3 max-w-3xl text-pretty leading-relaxed text-ink-soft">
      {$_('pricing.money_price', { values: { price: money.price } })}
    </p>
    <p class="mt-4 text-sm text-ink-faint">
      <a class="link-underline ring-focus text-ink" href={FUNDING.url} target="_blank" rel="noopener noreferrer"
        >{$_('pricing.money_link')}</a
      >
      · {$_('pricing.money_updated')}
    </p>
  </div>

  <div class="mt-14 grid gap-4 sm:grid-cols-3">
    {#each notes as n, i (n.title)}
      <div class="reveal rounded-3xl border border-white/[0.08] bg-black p-6" use:reveal={{ delay: i * 80 }}>
        <n.icon class="h-4 w-4 text-ink" />
        <h3 class="mt-3 font-semibold text-ink">{$_(n.title)}</h3>
        <p class="mt-1.5 text-sm leading-relaxed text-ink-soft">{$_(n.body)}</p>
      </div>
    {/each}
  </div>
</section>
