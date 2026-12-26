<script lang="ts">
  import { _ } from 'svelte-i18n';
  import { Star } from 'lucide-svelte';
  import { reveal } from '$lib/actions/reveal';
  import { AI_MODELS } from '$lib/aiModels';
  import AiSays from './AiSays.svelte';

  // Hoard's own three models, one row each, the same block on /ai and on the
  // home: press a name and it opens on what it does and what it really answers.
  // The fourth row is the repo they come from, asking for a star.
  //
  // Names and answers only, no marks or mascots: the owner turned down drawn
  // symbols for them (24-12-2026), and picked this layout (26-12). Rows open on
  // a press, not on hover, or the page would jump under the pointer.
  let { home = false }: { home?: boolean } = $props();

  // The home opens on Proteus: a number says it at a glance.
  // svelte-ignore state_referenced_locally
  let at = $state(home ? 2 : 0);

  const row = $derived(home ? 'py-5' : 'py-6');
  const name = $derived(
    `font-display font-semibold leading-none tracking-[-0.05em] ${
      home ? 'text-5xl sm:text-7xl' : 'text-6xl sm:text-8xl lg:text-[7.5rem]'
    }`
  );
</script>

<div class="reveal border-b border-line" use:reveal>
  {#each AI_MODELS as m, i (m.key)}
    <div class="border-t border-line">
      <button
        type="button"
        aria-expanded={i === at}
        aria-controls="ai-{m.key}"
        class="group flex w-full flex-wrap items-baseline justify-between gap-x-8 gap-y-2 text-left ring-focus {row}"
        onclick={() => (at = i)}
      >
        <span
          class="{name} transition-colors {i === at
            ? 'text-ink'
            : 'text-line-strong group-hover:text-ink-faint'}">{m.name}</span
        >
        <span
          class="text-lg transition-colors {i === at
            ? 'text-ink'
            : 'text-ink-faint group-hover:text-ink-soft'}">{$_(`ai.${m.key}_role`)}</span
        >
      </button>
      <!-- Hidden, not left out: the prerendered page carries all three. -->
      <div
        id="ai-{m.key}"
        class="grid gap-x-16 gap-y-6 pb-10 lg:grid-cols-2 {i === at ? '' : 'hidden'}"
      >
        <p class="text-pretty leading-relaxed text-ink-soft">{$_(`ai.${m.key}_body`)}</p>
        <div>
          <AiSays says={m.says} class="border-y border-line" />
          <p class="mt-3 text-sm text-ink-faint">{$_('ai.says_note')}</p>
        </div>
      </div>
    </div>
  {/each}

  <a
    href="https://github.com/rleeon/hoard-ai"
    target="_blank"
    rel="noopener noreferrer"
    class="anim-host flex w-full flex-wrap items-center justify-between gap-x-8 gap-y-3 border-t border-line text-amber-400 ring-focus transition-colors hover:text-amber-300 {row}"
  >
    <span class={name}>hoard-ai</span>
    <span class="flex items-center gap-3 text-lg">
      <Star data-anim="hop" class="h-6 w-6 fill-current" />
      {$_('ai.star_cta')}
    </span>
  </a>
</div>
