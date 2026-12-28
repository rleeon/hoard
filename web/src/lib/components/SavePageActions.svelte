<script lang="ts">
  import { onMount } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { Check, Copy } from 'lucide-svelte';
  import { localeHref } from '$lib/i18n/href';
  import { detectPlatform, sendToPc, type Platform } from '$lib/platform';

  let { paths = {} }: { paths?: Partial<Record<Platform, string>> } = $props();

  let platform = $state<ReturnType<typeof detectPlatform>>(null);
  onMount(() => (platform = detectPlatform()));

  // The page opens with the Windows folder, so that is what anyone whose system
  // has no folder of its own here gets. A game with no PC version has none.
  const path = $derived((platform && platform !== 'mobile' && paths[platform]) || paths.windows);

  let done = $state<'path' | 'link' | null>(null);
  function flash(what: 'path' | 'link') {
    done = what;
    setTimeout(() => {
      if (done === what) done = null;
    }, 2000);
  }
  async function copyPath() {
    try {
      await navigator.clipboard.writeText(path!);
      flash('path');
    } catch {
      /* clipboard blocked, the path is on the page to select by hand */
    }
  }
  async function send() {
    if (await sendToPc(location.origin + $localeHref('/download'))) flash('link');
  }

  const base =
    'glow pop-self inline-flex h-11 items-center justify-center gap-2 whitespace-nowrap rounded-lg border bg-black px-5 text-sm font-medium ring-focus transition-colors max-sm:grow';
  const green = `${base} border-emerald-800/80 text-emerald-500 hover:border-emerald-600 hover:text-emerald-400`;
  const quiet = `${base} border-white/10 text-ink-soft hover:border-white/30 hover:text-ink`;
</script>

<div class="my-7 flex flex-wrap gap-3">
  {#if platform === 'mobile'}
    <button type="button" onclick={send} class={green}>
      {done === 'link' ? $_('download.phone_copied') : $_('download.phone_cta')}
    </button>
  {:else}
    <a href={$localeHref('/download')} class={green}>
      {#if platform}
        {$_('guides.get_hoard')}
      {:else}
        <!-- The system is unknown until the script runs. Guessing by width keeps
             the row the same size on a phone, so the text below never jumps. -->
        <span class="max-sm:hidden">{$_('guides.get_hoard')}</span>
        <span class="sm:hidden">{$_('download.phone_cta')}</span>
      {/if}
    </a>
  {/if}
  {#if path}
    <button type="button" onclick={copyPath} class={quiet}>
      {#if done === 'path'}
        <Check class="h-4 w-4 text-ink" />
        {$_('press.copied')}
      {:else}
        <Copy class="h-4 w-4" />
        {$_('guides.copy_path')}
      {/if}
    </button>
  {/if}
</div>
