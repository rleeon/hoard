<script lang="ts">
  /** A line of text with its commands and file names in the code font. The
   *  translations mark them with backticks, which used to print as they were.
   *  An odd number of them is not a mark, so the line prints untouched. */
  let { text }: { text: string } = $props();

  const parts = $derived.by(() => {
    const split = text.split("`");
    return split.length % 2 ? split : [text];
  });
</script>

{#each parts as part, i (i)}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}
