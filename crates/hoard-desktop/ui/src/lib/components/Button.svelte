<script lang="ts">
  /**
   * The button of the dialogs and panels shared with the console: its variants
   * are the console's own button looks (`.cx-btn` in `console.css`), so a
   * dialog's buttons light, press and take the pad's focus like any other.
   *
   * - `primary`: the dialog's main action, the brighter glass. Not green: the
   *   green fill is Play's alone (`.cx-btn.play`).
   * - `secondary`, `outline`: glass, the ordinary action.
   * - `muted`: fainter glass, the way out beside it (Cancel).
   * - `ghost`: no fill until pointed at.
   * - `danger`: red, for what cannot be undone.
   *
   * `title` is drawn as the app's own tooltip (`data-tip`, `tooltip.ts`), not
   * the engine's.
   */
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes, HTMLAnchorAttributes } from "svelte/elements";
  import { Loader2 } from "@lucide/svelte";

  type Variant = "primary" | "secondary" | "ghost" | "danger" | "outline" | "muted";
  type Size = "md" | "lg";

  type Props = {
    variant?: Variant;
    size?: Size;
    loading?: boolean;
    href?: string;
    children: Snippet;
  } & HTMLButtonAttributes &
    HTMLAnchorAttributes;

  let {
    variant = "primary",
    size = "md",
    loading = false,
    href,
    disabled,
    children,
    type = "button",
    class: extraClass = "",
    title,
    ...rest
  }: Props = $props();

  const LOOK: Record<Variant, string> = {
    primary: "",
    secondary: "",
    outline: "",
    muted: "muted",
    ghost: "ghost",
    danger: "danger",
  };
  const cls = $derived(`cx-btn ${LOOK[variant]} ${size === "lg" ? "lg" : ""} ${extraClass}`);
</script>

{#if href}
  <a {href} class={cls} aria-disabled={disabled || loading ? "true" : undefined} data-tip={title} {...rest}>
    {#if loading}
      <Loader2 size="1.05em" class="animate-spin" />
    {/if}
    {@render children()}
  </a>
{:else}
  <button
    {type}
    class={cls}
    disabled={disabled || loading}
    data-nav-danger={variant === "danger" ? "" : undefined}
    data-tip={title}
    {...rest}
  >
    {#if loading}
      <Loader2 size="1.05em" class="animate-spin" />
    {/if}
    {@render children()}
  </button>
{/if}
