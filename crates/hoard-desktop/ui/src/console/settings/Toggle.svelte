<script lang="ts">
  /** A row with a switch. Given a `field` it is that pref, read from and
   *  written to `prefs`; otherwise `checked` and `onchange` say what it is.
   *  `alarm` paints it red while off, for the one switch whose off is a
   *  feature lost rather than a choice (the playtime recap). `tip` is what
   *  the switch's tooltip adds to `desc` (`tooltip.ts`). */
  import Coded from "../../lib/components/Coded.svelte";
  import type { Snippet } from "svelte";
  import type * as api from "../../lib/api";
  import { prefs } from "../../lib/stores/prefs";
  import { setPref } from "./prefs";
  import { Intent } from "../intent.svelte";

  let {
    title,
    desc = "",
    field,
    checked,
    onchange,
    disabled = false,
    alarm = false,
    tip,
    children,
  }: {
    title: string;
    desc?: string;
    field?: keyof api.Prefs;
    checked?: boolean;
    onchange?: (next: boolean) => void | Promise<void>;
    disabled?: boolean;
    alarm?: boolean;
    tip?: string;
    children?: Snippet;
  } = $props();

  // The switch moves when it is pressed, not when the service has answered:
  // waiting for the round trip, and greying it out meanwhile, read as the app
  // stalling (Dec 2026). `Intent` keeps it where it was sent until the saved
  // value agrees, and queues a second press behind the first.
  const sw = new Intent();
  const saved = $derived(field ? !!$prefs?.[field] : !!checked);
  const on = $derived(sw.shown("v", saved));
  const write = async (value: boolean) => {
    if (field) await setPref(field, value);
    else await onchange?.(value);
  };
</script>

<div class="cx-row" data-tip={tip || undefined}>
  <div>
    <div class="rt">{title}</div>
    {#if desc}<div class="rd"><Coded text={desc} /></div>{/if}
    {@render children?.()}
  </div>
  <div class="rc">
    <button
      type="button"
      class="cx-sw"
      class:alarm={alarm && !on}
      role="switch"
      aria-checked={on}
      aria-label={title}
      {disabled}
      use:sw.follow={["v", saved]}
      onclick={() => sw.press("v", saved, write)}
    ></button>
  </div>
</div>
