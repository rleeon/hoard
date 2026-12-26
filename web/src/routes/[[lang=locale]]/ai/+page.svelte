<script lang="ts">
  import { _ } from 'svelte-i18n';
  import Button from '$lib/components/Button.svelte';
  import Seo from '$lib/components/Seo.svelte';
  import AgentsStrip from '$lib/components/AgentsStrip.svelte';
  import AiModels from '$lib/components/AiModels.svelte';
  import { reveal } from '$lib/actions/reveal';
  import { localeHref } from '$lib/i18n/href';
  import { ArrowRight, Check, Copy } from 'lucide-svelte';

  // Word for word what `hoard agents` prints. It stays in English in every
  // locale: the agent reads it fine, and a translated copy would drift from
  // the one the binary hands out.
  const PROMPT =
    'Run `hoard agents --skill` and save the output as a skill for yourself, in whichever directory you load skills from (for example ~/.claude/skills/hoard/SKILL.md). Then read it.';
  const SKILL_URL =
    'https://github.com/rleeon/hoard/blob/main/crates/hoard-cli/src/agents/SKILL.md';
  const MODELS_URL = 'https://github.com/rleeon/hoard-ai';

  let copied = $state(false);
  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(PROMPT);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      /* clipboard blocked, the prompt is still there to select by hand */
    }
  }
</script>

<Seo path="/ai" key="ai" />

<!-- The hero is the home's, piece for piece. -->
<section class="relative">
  <div class="mx-auto max-w-6xl px-4 pb-16 pt-16 sm:px-6 sm:pb-20 sm:pt-24 2xl:pt-8">
    <div class="flex flex-col items-center text-center">
      <h1
        class="max-w-4xl text-balance text-[2.4rem] font-semibold leading-[1.05] text-ink sm:text-6xl lg:text-[4.4rem] animate-fade-up"
        style="animation-delay:0.05s"
      >
        {$_('ai.title_1')}<br />
        <span class="text-accent">{$_('ai.title_2')}</span>
      </h1>

      <p
        class="mt-6 max-w-2xl text-pretty text-[1.05rem] leading-relaxed text-ink-soft sm:text-lg animate-fade-up"
        style="animation-delay:0.12s"
      >
        {$_('ai.subtitle')}
      </p>

      <div
        class="mt-9 grid w-full max-w-lg grid-cols-1 gap-4 sm:grid-cols-2 animate-fade-up"
        style="animation-delay:0.2s"
      >
        <Button href={$localeHref('/download')} size="xl" variant="primary" full>
          {$_('hero.cta_start')}
        </Button>
        <Button href="#agents" size="xl" variant="mono" full>
          {$_('ai.cta_agents')}
        </Button>
      </div>
    </div>
  </div>
</section>

<!-- ───────── THE THREE ───────── -->
<section class="border-t border-line">
  <div class="mx-auto max-w-6xl px-4 py-20 sm:px-6 sm:py-24">
    <AiModels />
  </div>
</section>

<section class="border-t border-line">
  <div class="mx-auto max-w-6xl px-4 py-20 sm:px-6 sm:py-24">
    <h2 class="reveal text-balance text-3xl font-semibold text-ink sm:text-4xl" use:reveal>
      {$_('ai.behind_title')}
    </h2>
    <div class="mt-10 grid gap-x-12 gap-y-10 md:grid-cols-3">
      {#each ['behind1', 'behind2', 'behind3'] as b, i (b)}
        <div class="reveal border-t border-line-strong pt-5" use:reveal={{ delay: i * 80 }}>
          <h3 class="text-lg font-semibold text-ink">{$_(`ai.${b}_title`)}</h3>
          <p class="mt-2 text-pretty text-sm leading-relaxed text-ink-soft">{$_(`ai.${b}_body`)}</p>
          {#if b === 'behind2'}
            <a
              href={MODELS_URL}
              target="_blank"
              rel="noopener noreferrer"
              class="link-underline mt-4 inline-flex items-center gap-1.5 text-sm font-medium text-ink ring-focus hover:text-white"
            >
              {$_('ai.behind2_link')}
              <ArrowRight class="h-4 w-4" />
            </a>
          {/if}
        </div>
      {/each}
    </div>
  </div>
</section>

<!-- ───────── THE SKILL, A SEPARATE THING ───────── -->
<AgentsStrip class="border-y border-line bg-capsule" />

<section id="agents" class="scroll-mt-24">
  <div
    class="mx-auto grid max-w-6xl gap-x-16 gap-y-12 px-4 py-20 sm:px-6 sm:py-24 lg:grid-cols-2"
  >
    <div class="reveal min-w-0 lg:sticky lg:top-28 lg:self-start" use:reveal>
      <h2 class="text-balance text-4xl font-semibold leading-[1.05] text-ink sm:text-5xl">
        {$_('ai.skill_title')}
      </h2>
      <p class="mt-5 max-w-xl text-pretty leading-relaxed text-ink-soft">{$_('ai.skill_body')}</p>
      <div class="mt-8 grid max-w-md gap-3 sm:grid-cols-2">
        <Button href={$localeHref('/cli')} size="lg" variant="primary" full>
          {$_('ai.cta_cli')}
        </Button>
        <Button href={SKILL_URL} target="_blank" size="lg" variant="mono" full>
          {$_('ai.cta_skill')}
        </Button>
      </div>
      <p class="mt-5 max-w-md text-sm text-ink-faint">{$_('ai.works_any')}</p>
    </div>

    <ol class="min-w-0">
      {#each ['s1', 's2', 's3'] as s, i (s)}
        <li
          class="reveal border-t border-line py-8 first:border-t-0 first:pt-0 last:pb-0"
          use:reveal={{ delay: i * 80 }}
        >
          <h3 class="text-2xl font-semibold text-ink">{i + 1}. {$_(`ai.${s}_title`)}</h3>
          <p class="mt-2 text-pretty leading-relaxed text-ink-soft">{$_(`ai.${s}_body`)}</p>
          {#if s === 's2'}
            <div class="mt-5 flex items-stretch gap-2">
              <code
                class="min-w-0 flex-1 whitespace-pre-wrap break-words rounded-xl border border-line-strong bg-capsule px-4 py-3.5 font-mono text-[13px] leading-relaxed text-ink"
                >{PROMPT}</code
              >
              <button
                onclick={copyPrompt}
                class="glow pop-self anim-host grid w-12 flex-none place-items-center rounded-xl border border-white/15 bg-black text-ink-soft ring-focus transition-colors hover:border-white/40 hover:text-ink"
                aria-label={$_('cli.copy')}
              >
                {#if copied}
                  <Check data-anim="pop" class="h-4 w-4 text-ink" />
                {:else}
                  <Copy data-anim="pop" class="h-4 w-4" />
                {/if}
              </button>
            </div>
          {/if}
        </li>
      {/each}
    </ol>
  </div>
</section>

<!-- Each claim here is a rule in SKILL.md; reword one only if the skill still
     says it. -->
<section class="border-t border-line">
  <div class="mx-auto max-w-6xl px-4 py-20 sm:px-6 sm:py-24">
    <h2 class="reveal text-balance text-3xl font-semibold text-ink sm:text-4xl" use:reveal>
      {$_('ai.safe_title')}
    </h2>
    <div class="mt-10 grid gap-x-12 gap-y-10 md:grid-cols-3">
      {#each ['safe1', 'safe2', 'safe3'] as s, i (s)}
        <div class="reveal border-t border-line-strong pt-5" use:reveal={{ delay: i * 80 }}>
          <h3 class="text-lg font-semibold text-ink">{$_(`ai.${s}_title`)}</h3>
          <p class="mt-2 text-pretty text-sm leading-relaxed text-ink-soft">{$_(`ai.${s}_body`)}</p>
        </div>
      {/each}
    </div>
  </div>
</section>
