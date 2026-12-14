<script lang="ts">
  /** A translated sentence with paths in it, each one a `PathLink`. The
   *  sentence stays whole for the translators: the paths are found in it
   *  after `$_` has put them there. */
  import PathLink from "./PathLink.svelte";
  import { splitPaths } from "../utils/pathLink";

  let { text, paths, nested = false }: { text: string; paths: (string | null | undefined)[]; nested?: boolean } =
    $props();
</script>

{#each splitPaths(text, paths) as part, i (i)}{#if part.path}<PathLink path={part.text} {nested} />{:else}{part.text}{/if}{/each}
