<script lang="ts">
  /**
   * The games found in a folder where several keep their saves loose, as
   * emulators do (`hoard_agent::filegroup`): each is a save of its own that
   * copies and restores only its files. All start ticked. The dialog it is in
   * owns the buttons, through `add`.
   */
  import { _ } from "svelte-i18n";
  import { addSharedGames, type LooseGame, type TrackedSave } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";
  import { formatBytes } from "../utils/format";

  let {
    games,
    chosen = $bindable(0),
    disabled = false,
  }: {
    games: LooseGame[];
    /** How many are ticked, for the dialog's button. */
    chosen?: number;
    disabled?: boolean;
  } = $props();

  let off = $state<string[]>([]);
  const on = $derived(games.filter((g) => !off.includes(g.path)));
  $effect(() => {
    chosen = on.length;
  });

  function toggle(path: string) {
    off = off.includes(path) ? off.filter((p) => p !== path) : [...off, path];
  }

  function detail(g: LooseGame): string {
    if (g.files === 0) return $_("shared.in_cloud");
    const parts = [$_("filetypes.files", { values: { n: g.files } })];
    if (g.states > 0) parts.push($_("shared.states", { values: { n: g.states } }));
    parts.push(formatBytes(g.bytes));
    return parts.join(" · ");
  }

  /** Adds the ticked ones. `null` when none could be. */
  export async function add(): Promise<TrackedSave[] | null> {
    try {
      const { saves, failed } = await addSharedGames(on);
      if (saves.length > 0) toastSuccess($_("shared.added", { values: { n: saves.length } }));
      if (failed.length > 0) {
        toastError($_("many.failed", { values: { n: failed.length, name: failed[0].name, why: failed[0].error } }));
      }
      return saves.length > 0 ? saves : null;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
      return null;
    }
  }
</script>

<div class="cx-mstack">
  <div class="cx-grp">{$_("shared.title", { values: { n: games.length } })}</div>
  <div class="cx-mstack max-h-[calc(var(--u)*300)] overflow-y-auto">
    {#each games as g (g.path)}
      <button
        type="button"
        class="cx-choice"
        role="checkbox"
        aria-checked={!off.includes(g.path)}
        {disabled}
        onclick={() => toggle(g.path)}
      >
        <span class="cx-check" aria-hidden="true"></span>
        <div class="side">
          <div class="rt">{g.name}</div>
          <div class="rd">{detail(g)}</div>
        </div>
      </button>
    {/each}
  </div>
  <p class="note">{$_("shared.note")}</p>
</div>
