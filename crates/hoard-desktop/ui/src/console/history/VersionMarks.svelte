<script lang="ts">
  /**
   * The two switches of a version: pinned at the top, with its place beside
   * it, and secured. Apart on purpose: one is where it is shown, the other
   * whether a cleanup may delete it.
   */
  import { Pin, ShieldCheck } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import type { VersionMarks } from "../../lib/api";
  import Stepper from "../settings/Stepper.svelte";

  let {
    place,
    count,
    secured,
    onMark,
  }: {
    /** Its place among the pinned ones, from 1; 0 when it is not pinned. */
    place: number;
    count: number;
    secured: boolean;
    onMark: (marks: VersionMarks) => void;
  } = $props();

  const places = $derived(Array.from({ length: count }, (_x, i) => i + 1));
</script>

{#if place > 0}
  <Stepper
    value={place}
    options={places}
    label={String}
    clamp
    disabled={count < 2}
    tip={$_("tip.pin_place")}
    onchange={(n) => onMark({ pin_order: n })}
  />
{/if}
<button
  type="button"
  class="cx-btn muted cx-mark"
  aria-pressed={place > 0}
  aria-label={$_("history.pin")}
  data-tip={$_(place > 0 ? "tip.unpin_version" : "tip.pin_version")}
  onclick={() => onMark({ pin_order: place > 0 ? 0 : count + 1 })}><Pin size="1.05em" /></button
>
<button
  type="button"
  class="cx-btn muted cx-mark"
  aria-pressed={secured}
  aria-label={$_("history.secure")}
  data-tip={$_(secured ? "tip.unsecure_version" : "tip.secure_version")}
  onclick={() => onMark({ is_pinned: !secured })}><ShieldCheck size="1.05em" /></button
>
