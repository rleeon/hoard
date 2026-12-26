<script lang="ts">
  import { _, locale } from 'svelte-i18n';
  import type { AiModel, Verdict } from '$lib/aiModels';

  // What one model answered, line by line: a yes in white, a no in grey. A save
  // that shrank also gets a bar, to scale: the white part is what is left of it.
  let { says, class: className = '' }: { says: AiModel['says']; class?: string } = $props();

  const mb = $derived(
    new Intl.NumberFormat($locale ?? 'en', { minimumFractionDigits: 1, maximumFractionDigits: 1 })
  );
  const pct = $derived(new Intl.NumberFormat($locale ?? 'en', { style: 'percent' }));
  const quiet = (v: Verdict) => v === 'no' || v === 'same';
</script>

<ul class="font-mono text-[13px] leading-relaxed {className}">
  {#each says as s (s.what)}
    <li
      class="border-t border-line py-3 first:border-t-0 {quiet(s.verdict)
        ? 'text-ink-faint'
        : 'text-ink'}"
    >
      <div class="flex items-baseline justify-between gap-6">
        <!-- A long path breaks after a slash, never inside a name. -->
        <span class="min-w-0"
          >{#each s.what.split('/') as f, i (i)}{#if i}/<wbr />{/if}{f}{/each}</span
        >
        <span class="flex-none whitespace-nowrap">
          {#if typeof s.verdict === 'object'}
            {mb.format(s.verdict.from / 1e6)} → {mb.format(s.verdict.to / 1e6)} MB
            <b class="ml-3 text-[15px] font-semibold"
              >−{pct.format(1 - s.verdict.to / s.verdict.from)}</b
            >
          {:else}
            {$_(`ai.says_${s.verdict}`)}
          {/if}
        </span>
      </div>
      {#if typeof s.verdict === 'object'}
        <div class="mt-2.5 h-1.5 bg-line-strong" aria-hidden="true">
          <div class="h-full bg-ink" style:width="{(100 * s.verdict.to) / s.verdict.from}%"></div>
        </div>
      {/if}
    </li>
  {/each}
</ul>
