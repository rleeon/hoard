<script lang="ts">
  /**
   * "File types" in History: which types of one tracked folder this machine
   * backs up and syncs (`hoard_agent::filerules`).
   *
   * A ticked type syncs between the machines that have it ticked; the rule is
   * this machine's and does not travel. The boxes start from what the
   * automatic rules decide, so whoever never opens this notices nothing, and
   * only the differences are saved.
   */
  import { Check, FileType, Minus, Plus, RotateCcw, Search, X } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import Button from "./Button.svelte";
  import Modal from "./Modal.svelte";
  import * as api from "../api";
  import type { FileRules, FileTypeRow } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";
  import { formatBytes } from "../utils/format";

  type Mark = boolean | "mixed";
  type Row = FileTypeRow & { added?: boolean };

  let {
    saveId,
    localPath,
    gameSlug,
    disabled = false,
    legacyAllowConfig = false,
    onSaved,
  }: {
    saveId: string;
    localPath: string;
    gameSlug: string;
    disabled?: boolean;
    /** The game was set to "restore settings: yes" before this panel existed:
     *  its config starts ticked, and saving moves that into the rule. */
    legacyAllowConfig?: boolean;
    onSaved?: () => void;
  } = $props();

  let open = $state(false);
  let loading = $state(false);
  let saving = $state(false);
  let singleFile = $state(false);
  let rows = $state<Row[]>([]);
  let marks = $state<Record<string, Mark>>({});
  let initial = $state<Record<string, Mark>>({});
  let query = $state("");
  let adding = $state(false);
  let newExt = $state("");
  let addInput = $state<HTMLInputElement | null>(null);
  let hasRules = $state(false);

  function ruleCount(r: FileRules): number {
    return (r.include?.length ?? 0) + (r.exclude?.length ?? 0);
  }

  $effect(() => {
    const path = localPath;
    if (!path || disabled) {
      hasRules = false;
      return;
    }
    api
      .saveFileRules(path)
      .then((r) => (hasRules = ruleCount(r) > 0))
      .catch(() => (hasRules = false));
  });

  function autoMark(r: Row): Mark {
    if (r.auto !== "save") return false;
    return r.copies + r.left_out > 0 ? "mixed" : true;
  }

  async function openPanel() {
    open = true;
    loading = true;
    query = "";
    adding = false;
    try {
      const res = await api.saveFileTypes(localPath, gameSlug);
      singleFile = res.single_file;
      const include = new Set(res.rules.include ?? []);
      const exclude = new Set(res.rules.exclude ?? []);
      rows = res.rows.map((r) => ({ ...r, added: r.files === 0 && include.has(r.ext) }));
      const start: Record<string, Mark> = {};
      for (const r of rows) {
        if (include.has(r.ext)) start[r.ext] = true;
        else if (exclude.has(r.ext)) start[r.ext] = false;
        else if (legacyAllowConfig && r.auto === "copy") start[r.ext] = true;
        else start[r.ext] = autoMark(r);
      }
      initial = start;
      marks = { ...start };
    } catch (e) {
      open = false;
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      loading = false;
    }
  }

  function toggle(r: Row) {
    marks[r.ext] = marks[r.ext] !== true;
  }

  function label(r: Row): string {
    return r.ext === "" ? $_("filetypes.no_ext") : `.${r.ext}`;
  }

  const REASONS = {
    dump: "filetypes.reason_dump",
    junk: "filetypes.reason_junk",
    game: "filetypes.reason_game",
    learn: "filetypes.reason_learn",
    removed: "filetypes.reason_removed",
  } as const;

  function note(r: Row): { text: string; tone: "muted" | "warn" | "accent" } | null {
    const m = marks[r.ext];
    if (r.added) return { text: $_("filetypes.note_added"), tone: "accent" };
    if (m === "mixed") {
      const values = { n: r.copies || r.left_out, total: r.files };
      return {
        text: $_(r.copies ? "filetypes.note_mixed" : "filetypes.note_mixed_off", { values }),
        tone: "muted",
      };
    }
    if (m === true) return null;
    if (r.auto === "save") return { text: $_("filetypes.note_save_off"), tone: "warn" };
    if (r.auto === "copy") return { text: $_("filetypes.note_copy"), tone: "muted" };
    return r.reason ? { text: $_(REASONS[r.reason]), tone: "muted" } : null;
  }

  function cleanExt(s: string): string {
    return s.trim().replace(/^\*?\./, "").toLowerCase();
  }

  const cleanQuery = $derived(cleanExt(query));
  const visible = $derived(
    cleanQuery ? rows.filter((r) => label(r).toLowerCase().includes(cleanQuery)) : rows,
  );
  const changes = $derived(
    rows.filter((r) => marks[r.ext] !== initial[r.ext]).length +
      Object.keys(initial).filter((ext) => !rows.some((r) => r.ext === ext)).length,
  );

  function startAdd() {
    adding = true;
    newExt = cleanQuery;
    queueMicrotask(() => addInput?.focus());
  }

  function commitAdd() {
    const ext = cleanExt(newExt);
    if (!ext || ext.includes("/") || ext.includes("\\")) return;
    if (!rows.some((r) => r.ext === ext)) {
      rows.unshift({
        ext,
        files: 0,
        bytes: 0,
        auto: "off",
        copies: 0,
        left_out: 0,
        reason: null,
        added: true,
      });
    }
    marks[ext] = true;
    adding = false;
    newExt = "";
    query = "";
  }

  /** Back to what the automatic rules decide. Saving then clears the rule. */
  function reset() {
    rows = rows.filter((r) => !r.added);
    marks = Object.fromEntries(rows.map((r) => [r.ext, autoMark(r)]));
  }

  async function submit() {
    saving = true;
    try {
      const include = rows
        .filter((r) => marks[r.ext] === true && autoMark(r) !== true)
        .map((r) => r.ext);
      const exclude = rows
        .filter((r) => marks[r.ext] === false && autoMark(r) !== false)
        .map((r) => r.ext);
      await api.setSaveFileRules(saveId, include, exclude);
      hasRules = include.length + exclude.length > 0;
      open = false;
      toastSuccess($_("filetypes.saved"));
      onSaved?.();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      saving = false;
    }
  }
</script>

<Button
  variant="muted"
  {disabled}
  title={disabled ? $_("history.allow_config_game_orphan") : undefined}
  onclick={openPanel}
>
  <FileType size={14} data-anim="pop" />
  {$_("filetypes.button")}
  {#if hasRules}
    <span
      class="ml-0.5 h-1.5 w-1.5 rounded-full bg-emerald-500"
      title={$_("filetypes.has_rules")}
      aria-label={$_("filetypes.has_rules")}
    ></span>
  {/if}
</Button>

<Modal
  {open}
  title={$_("filetypes.title")}
  description={$_("filetypes.desc")}
  scrollBody
  onClose={() => (open = false)}
>
  {#if singleFile}
    <p class="text-sm text-zinc-400">{$_("filetypes.single_file")}</p>
  {:else}
    <div class="flex items-center gap-2">
      <button
        type="button"
        class="flex h-10 w-10 shrink-0 items-center justify-center rounded-md border border-zinc-700 bg-layer-2 text-zinc-300 transition-colors hover:border-[var(--color-accent)] hover:text-emerald-400"
        aria-label={$_("filetypes.add")}
        title={$_("filetypes.add")}
        disabled={loading}
        onclick={startAdd}
      >
        <Plus size={16} />
      </button>
      <div class="relative min-w-0 flex-1">
        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-zinc-500">
          <Search size={16} />
        </span>
        <input
          type="text"
          bind:value={query}
          placeholder={$_("filetypes.search")}
          aria-label={$_("filetypes.search")}
          class="block h-10 w-full rounded-md border border-zinc-700 bg-layer-2 pl-9 pr-3 text-sm text-zinc-100 placeholder-zinc-500 outline-none transition-colors focus:border-[var(--color-accent)] focus:ring-1 focus:ring-[var(--color-accent)]"
        />
      </div>
    </div>

    {#if adding}
      <form
        class="mt-2 flex items-center gap-2 rounded-md border border-white/[0.08] bg-layer-2 p-2"
        onsubmit={(e) => {
          e.preventDefault();
          commitAdd();
        }}
      >
        <span class="pl-1 text-sm text-zinc-500">.</span>
        <input
          bind:this={addInput}
          bind:value={newExt}
          placeholder={$_("filetypes.add_placeholder")}
          aria-label={$_("filetypes.add_placeholder")}
          class="min-w-0 flex-1 bg-transparent text-sm text-zinc-100 placeholder-zinc-600 outline-none"
          onkeydown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              adding = false;
            }
          }}
        />
        <Button variant="outline" type="submit" disabled={!cleanExt(newExt)}>
          {$_("filetypes.add")}
        </Button>
        <button
          type="button"
          class="rounded p-1 text-zinc-500 hover:text-zinc-300"
          aria-label={$_("common.cancel")}
          onclick={() => (adding = false)}
        >
          <X size={14} />
        </button>
      </form>
    {/if}

    <ul class="mt-3 divide-y divide-white/[0.06] rounded-lg border border-white/[0.08] bg-layer-2">
      {#if loading}
        {#each [0, 1, 2, 3] as i (i)}
          <li class="flex items-center gap-3 px-3 py-3">
            <span class="h-4 w-4 animate-pulse rounded-[4px] bg-zinc-800"></span>
            <span class="h-3 w-24 animate-pulse rounded bg-zinc-800"></span>
          </li>
        {/each}
      {:else if visible.length === 0}
        <li class="px-3 py-4 text-sm text-zinc-500">
          {cleanQuery
            ? $_("filetypes.nothing", { values: { ext: cleanQuery } })
            : $_("filetypes.empty")}
        </li>
      {:else}
        {#each visible as r (r.ext)}
          {@const m = marks[r.ext]}
          {@const n = note(r)}
          <li>
            <button
              type="button"
              role="checkbox"
              aria-checked={m === "mixed" ? "mixed" : m}
              class="flex w-full items-start gap-3 px-3 py-2.5 text-left transition-colors hover:bg-layer-3"
              onclick={() => toggle(r)}
            >
              <span
                class="mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] border transition-colors
                  {m === false
                  ? 'border-zinc-600 bg-zinc-900'
                  : 'border-emerald-500 bg-emerald-600 text-emerald-50'}"
              >
                {#if m === true}
                  <Check size={12} strokeWidth={3} />
                {:else if m === "mixed"}
                  <Minus size={12} strokeWidth={3} />
                {/if}
              </span>
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline justify-between gap-3">
                  <span class="truncate font-mono text-sm text-zinc-100">{label(r)}</span>
                  <span class="shrink-0 text-xs tabular-nums text-zinc-500">
                    {#if r.files === 0}
                      {$_("filetypes.new_type")}
                    {:else}
                      {$_("filetypes.files", { values: { n: r.files } })} · {formatBytes(r.bytes)}
                    {/if}
                  </span>
                </span>
                {#if n}
                  <span
                    class="mt-0.5 block text-xs
                      {n.tone === 'warn'
                      ? 'text-amber-400'
                      : n.tone === 'accent'
                        ? 'text-emerald-400'
                        : 'text-zinc-500'}"
                  >
                    {n.text}
                  </span>
                {/if}
              </span>
            </button>
          </li>
        {/each}
      {/if}
    </ul>
  {/if}

  {#snippet footer()}
    <div class="flex w-full items-center gap-2">
      {#if !singleFile}
        <Button variant="ghost" disabled={loading || saving} onclick={reset}>
          <RotateCcw size={14} />
          {$_("filetypes.reset")}
        </Button>
        {#if changes > 0}
          <span class="text-xs text-zinc-500">
            {$_("filetypes.changes", { values: { n: changes } })}
          </span>
        {/if}
      {/if}
      <span class="flex-1"></span>
      <Button variant="muted" disabled={saving} onclick={() => (open = false)}>
        {$_("common.cancel")}
      </Button>
      {#if !singleFile}
        <Button variant="outline" loading={saving} disabled={changes === 0} onclick={submit}>
          {$_("common.save")}
        </Button>
      {/if}
    </div>
  {/snippet}
</Modal>
