<script lang="ts">
  /**
   * Form input with an optional label, hint, leading icon, and inline error.
   *
   * Designed for the wizard screens where each field stands on its own. The
   * error message takes priority over the hint when both are present.
   */
  import type { HTMLInputAttributes } from "svelte/elements";

  // Lucide icons in svelte-5 mode have their own Component<...> signature
  // that does not match a generic `Component<{ size?, class? }>` shape, so
  // we keep this `any`-typed and rely on the prop name to document intent.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  type IconComponent = any;

  type Props = {
    label?: string;
    hint?: string;
    error?: string | null;
    icon?: IconComponent;
    value?: string;
  } & Omit<HTMLInputAttributes, "value">;

  let {
    label,
    hint,
    error = null,
    icon: Icon,
    value = $bindable(""),
    type = "text",
    id = `input-${Math.random().toString(36).slice(2, 9)}`,
    class: extraClass = "",
    ...rest
  }: Props = $props();
</script>

<div class={`cx-inp ${extraClass}`}>
  {#if label}
    <label for={id}>{label}</label>
  {/if}

  <div class="box">
    {#if Icon}
      <span class="ico"><Icon size="1em" /></span>
    {/if}
    <input
      {id}
      {type}
      bind:value
      class="cx-input"
      class:bad={!!error}
      class:withico={!!Icon}
      aria-invalid={error ? "true" : undefined}
      aria-describedby={error ? `${id}-error` : hint ? `${id}-hint` : undefined}
      {...rest}
    />
  </div>

  {#if error}
    <p id={`${id}-error`} class="err">{error}</p>
  {:else if hint}
    <p id={`${id}-hint`} class="hint">{hint}</p>
  {/if}
</div>
