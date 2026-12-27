<script lang="ts">
  /**
   * A version's name, renamed by pressing it. Enter or leaving the field keeps
   * what was typed, Escape drops it, and leaving it empty gives the version its
   * own name back.
   */
  import { Pencil } from "@lucide/svelte";
  import { tick } from "svelte";
  import { _ } from "svelte-i18n";
  import { offerUndo } from "../../lib/actions/navUndo";
  import { byKeys, navFocus } from "../../lib/actions/spatialNav";
  import { typeHere } from "../../lib/stores/keyboard";

  let {
    name,
    fallback,
    tip,
    editable,
    onRename,
  }: {
    name: string | null;
    /** What it is called without a name of the user's. */
    fallback: string;
    /** What the fallback leaves out, where nothing can be renamed. */
    tip?: string;
    editable: boolean;
    onRename: (name: string) => void;
  } = $props();

  let editing = $state(false);
  let draft = $state("");
  let field = $state<HTMLInputElement>();
  let button = $state<HTMLButtonElement>();

  async function start(typed?: string) {
    draft = typed ?? name ?? "";
    editing = true;
    await tick();
    if (field) typeHere(field, () => void finish(true, true));
  }
  async function finish(save: boolean, refocus: boolean) {
    if (!editing) return;
    editing = false;
    if (save && draft.trim() !== (name ?? "")) onRename(draft.trim());
    if (!refocus) return;
    await tick();
    if (button && byKeys()) navFocus(button);
    else button?.focus();
  }
  // Heard on the way down: the page listens on its own element, which hears
  // Escape before Svelte's delegated handlers do, and left for the covers.
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    const typed = draft;
    void finish(e.key === "Enter", true);
    if (e.key === "Escape")
      offerUndo(() => {
        if (button?.isConnected) void start(typed);
      });
  }
</script>

{#if editing}
  <input
    bind:this={field}
    bind:value={draft}
    class="cx-input cx-vname"
    data-back="common.cancel"
    maxlength="60"
    placeholder={fallback}
    aria-label={$_("history.name_aria")}
    onkeydowncapture={onkeydown}
    onblur={() => finish(true, false)}
  />
{:else if editable}
  <button bind:this={button} type="button" class="cx-vname" data-tip={$_("tip.name_version")} onclick={() => start()}
    ><span>{name ?? fallback}</span><Pencil size="0.8em" /></button
  >
{:else}
  <span data-tip={tip}>{name ?? fallback}</span>
{/if}
