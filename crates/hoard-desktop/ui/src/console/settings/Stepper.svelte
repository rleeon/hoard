<script lang="ts" generics="T">
  /** ‹ value ›: a choice among a few, which the pad moves through without a
   *  list to open. Wraps around unless `clamp`. `tip` explains the choice
   *  showing, where the row says nothing of it. */
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  let {
    value,
    options,
    label,
    onchange,
    clamp = false,
    disabled = false,
    tip,
  }: {
    value: T;
    options: T[];
    label: (v: T) => string;
    onchange: (v: T) => void;
    clamp?: boolean;
    disabled?: boolean;
    tip?: string;
  } = $props();

  function step(dir: 1 | -1) {
    const n = options.length;
    const at = Math.max(0, options.indexOf(value));
    const next = clamp ? Math.min(n - 1, Math.max(0, at + dir)) : (at + dir + n) % n;
    if (next !== at) onchange(options[next]);
  }
</script>

<span class="cx-lim" data-tip={tip}>
  <button type="button" aria-label={$_("console.less")} {disabled} onclick={() => step(-1)}
    ><ChevronLeft size="1em" /></button
  >
  <b>{label(value)}</b>
  <button type="button" aria-label={$_("console.more")} {disabled} onclick={() => step(1)}
    ><ChevronRight size="1em" /></button
  >
</span>
