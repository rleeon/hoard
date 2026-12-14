<script lang="ts">
  /**
   * A path the app prints, in blue. Pressed, it is copied to the clipboard and
   * then opened in the file manager (`copyAndReveal`); a tick says it was copied.
   * What does not read as a path (a Flatpak's app id, an empty value) stays
   * plain text, so a caller can hand over whatever it printed before.
   *
   * A span with the link role rather than a button: a button is an inline block,
   * so a long path inside a truncated line lost its ellipsis, and inside a
   * choice row (which is a button) a button cannot be nested at all. `nested`
   * is that case: out of the tab order, and the press stops here instead of
   * also picking the row. Enter reaches it through the console's navigation,
   * which presses anything with the link role.
   */
  import { _ } from "svelte-i18n";
  import { copyAndReveal, isSystemPath } from "../utils/pathLink";

  let {
    path,
    label,
    nested = false,
    class: klass = "",
  }: { path: string | null | undefined; label?: string; nested?: boolean; class?: string } = $props();

  let copied = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(timer));

  async function press(e: Event) {
    e.preventDefault();
    e.stopPropagation();
    if (!path || !(await copyAndReveal(path.trim()))) return;
    copied = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied = false), 1600);
  }
</script>

{#if isSystemPath(path)}<span
    role="link"
    tabindex={nested ? -1 : 0}
    class="cx-path {klass}"
    class:copied
    data-tip={$_("tip.path_link")}
    onclick={press}
    onkeydown={(e) => e.key === " " && press(e)}>{label ?? path}</span
  >{:else}{label ?? path ?? ""}{/if}
