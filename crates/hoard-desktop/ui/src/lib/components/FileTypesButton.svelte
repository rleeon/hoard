<script lang="ts">
  /**
   * "File types", one of the folder's boxes in Versions: which types of one
   * tracked folder this machine backs up and syncs (`hoard_agent::filerules`).
   *
   * A ticked type syncs between the machines that have it ticked; the rule is
   * this machine's and does not travel. The boxes start from what the
   * automatic rules decide, so whoever never opens this notices nothing, and
   * only the differences are saved.
   *
   * A ticked type opens into its files, and one unticked there is left out on
   * its own: not copied, and a restore does not touch it on this machine.
   */
  import { ChevronDown, Minus, Plus, RotateCcw, Search, X } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import Button from "./Button.svelte";
  import Modal from "./Modal.svelte";
  import { byKeys, navFocus } from "../actions/spatialNav";
  import * as api from "../api";
  import type { FileRules, FileTypeRow, TypeFiles } from "../api";
  import { typeHere } from "../stores/keyboard";
  import { toastError, toastSuccess } from "../stores/toasts";
  import { formatBytes } from "../utils/format";

  type Mark = boolean | "mixed";
  type Row = FileTypeRow & { added?: boolean };

  let {
    saveId,
    localPath,
    gameSlug,
    legacyAllowConfig = false,
    onSaved,
  }: {
    saveId: string;
    localPath: string;
    gameSlug: string;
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
  let addOpener = $state<HTMLButtonElement | null>(null);
  /** Files left out one by one, by path. Windows does not tell capitals apart,
   *  so they are compared without them. */
  let skip = $state<string[]>([]);
  let initialSkip = $state<string[]>([]);
  /** The types opened into their files; `null` while the list is on its way. */
  let filesOf = $state<Record<string, TypeFiles | null>>({});
  /** How many types and files the user set by hand; the rest follow the
   *  automatic rules. */
  let ruled = $state(0);

  function ruleCount(r: FileRules): number {
    return (r.include?.length ?? 0) + (r.exclude?.length ?? 0) + (r.skip?.length ?? 0);
  }

  $effect(() => {
    const path = localPath;
    api
      .saveFileRules(path)
      .then((r) => (ruled = ruleCount(r)))
      .catch(() => (ruled = 0));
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
    filesOf = {};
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
      skip = [...(res.rules.skip ?? [])];
      initialSkip = [...skip];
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

  const sameFile = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  const isSkipped = (path: string) => skip.some((s) => sameFile(s, path));

  function toggleFile(path: string) {
    skip = isSkipped(path) ? skip.filter((s) => !sameFile(s, path)) : [...skip, path];
  }

  async function toggleFiles(r: Row) {
    if (r.ext in filesOf) {
      delete filesOf[r.ext];
      return;
    }
    filesOf[r.ext] = null;
    try {
      const got = await api.saveFilesOfType(localPath, r.ext);
      if (r.ext in filesOf) filesOf[r.ext] = got;
    } catch (e) {
      delete filesOf[r.ext];
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  const extOf = (path: string) => {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
  };
  const skippedOf = (r: Row) => skip.filter((s) => extOf(s) === r.ext).length;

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
      Object.keys(initial).filter((ext) => !rows.some((r) => r.ext === ext)).length +
      skip.filter((s) => !initialSkip.some((i) => sameFile(i, s))).length +
      initialSkip.filter((i) => !skip.some((s) => sameFile(i, s))).length,
  );

  function startAdd() {
    adding = true;
    newExt = cleanQuery;
    queueMicrotask(() => {
      if (addInput) typeHere(addInput);
    });
  }

  function cancelAdd() {
    adding = false;
    if (addOpener && byKeys()) navFocus(addOpener);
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
    skip = [];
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
      await api.setSaveFileRules(saveId, include, exclude, skip);
      ruled = include.length + exclude.length + skip.length;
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

<button type="button" class="cx-box" data-tip={$_("tip.file_types")} onclick={openPanel}>
  <small>{$_("filetypes.button")}</small>
  <b>{ruled > 0 ? $_("filetypes.ruled", { values: { n: ruled } }) : $_("filetypes.auto")}</b>
</button>

<Modal
  {open}
  title={$_("filetypes.title")}
  description={$_("filetypes.desc")}
  scrollBody
  onClose={() => (open = false)}
>
  {#if singleFile}
    <p>{$_("filetypes.single_file")}</p>
  {:else}
    <div class="cx-ftbar">
      <button
        type="button"
        class="cx-ico"
        aria-label={$_("filetypes.add")}
        data-tip={$_("filetypes.add")}
        disabled={loading}
        bind:this={addOpener}
        onclick={startAdd}
      >
        <Plus size="1.1em" />
      </button>
      <label class="cx-ftsearch">
        <Search size="1em" />
        <input
          type="text"
          class="cx-input"
          bind:value={query}
          placeholder={$_("filetypes.search")}
          aria-label={$_("filetypes.search")}
        />
      </label>
    </div>

    {#if adding}
      <form
        class="cx-ftadd"
        onsubmit={(e) => {
          e.preventDefault();
          commitAdd();
        }}
      >
        <span class="dot">.</span>
        <input
          bind:this={addInput}
          bind:value={newExt}
          class="cx-input"
          placeholder={$_("filetypes.add_placeholder")}
          aria-label={$_("filetypes.add_placeholder")}
          data-own-escape
          onkeydown={(e) => {
            if (e.key !== "Escape") return;
            e.preventDefault();
            e.stopPropagation();
            cancelAdd();
          }}
        />
        <Button variant="secondary" type="submit" disabled={!cleanExt(newExt)}>
          {$_("filetypes.add")}
        </Button>
        <button type="button" class="cx-ico" aria-label={$_("common.cancel")} onclick={cancelAdd}>
          <X size="1em" />
        </button>
      </form>
    {/if}

    <ul class="cx-ftlist">
      {#if loading}
        {#each [0, 1, 2, 3] as i (i)}
          <li class="wait"><span></span><span></span></li>
        {/each}
      {:else if visible.length === 0}
        <li class="none">
          {cleanQuery ? $_("filetypes.nothing", { values: { ext: cleanQuery } }) : $_("filetypes.empty")}
        </li>
      {:else}
        {#each visible as r (r.ext)}
          {@const m = marks[r.ext]}
          {@const n = note(r)}
          <li>
            <button
              type="button"
              role="checkbox"
              class="cx-ftrow"
              aria-checked={m === "mixed" ? "mixed" : m}
              onclick={() => toggle(r)}
            >
              <span class="cx-check" aria-checked={m === "mixed" ? "mixed" : m} aria-hidden="true">
                {#if m === "mixed"}<Minus size="0.85em" />{/if}
              </span>
              <span class="txt">
                <span class="top">
                  <span class="ext mono">{label(r)}</span>
                  <span class="sz">
                    {#if r.files === 0}
                      {$_("filetypes.new_type")}
                    {:else}
                      {$_("filetypes.files", { values: { n: r.files } })} · {formatBytes(r.bytes)}
                    {/if}
                  </span>
                </span>
                {#if n}<span class="why {n.tone}">{n.text}</span>{/if}
              </span>
            </button>
            <!-- One file is the type: its own box says it. -->
            {#if m !== false && (r.files > 1 || skippedOf(r) > 0)}
              {@const listed = filesOf[r.ext]}
              {@const out = skippedOf(r)}
              <button type="button" class="cx-ftmore" aria-expanded={r.ext in filesOf} onclick={() => toggleFiles(r)}>
                {r.ext in filesOf ? $_("filetypes.hide_files") : $_("filetypes.pick_files")}
                <ChevronDown size="1em" class="chev" />
                {#if out > 0}<span class="out">{$_("filetypes.files_out", { values: { n: out } })}</span>{/if}
              </button>
              {#if listed}
                <ul class="cx-ftfiles">
                  {#each listed.files as f (f.path)}
                    {@const off = isSkipped(f.path)}
                    <li>
                      <button
                        type="button"
                        role="checkbox"
                        class="cx-ftrow"
                        aria-checked={!off}
                        onclick={() => toggleFile(f.path)}
                      >
                        <span class="cx-check" aria-checked={!off} aria-hidden="true"></span>
                        <span class="txt">
                          <span class="top">
                            <span class="ext mono">{f.path}</span>
                            <span class="sz">{formatBytes(f.bytes)}</span>
                          </span>
                          {#if off}<span class="why muted">{$_("filetypes.file_off")}</span>{/if}
                        </span>
                      </button>
                    </li>
                  {/each}
                  {#if listed.more > 0}
                    <li class="none">{$_("filetypes.more_files", { values: { n: listed.more } })}</li>
                  {/if}
                </ul>
              {/if}
            {/if}
          </li>
        {/each}
      {/if}
    </ul>
  {/if}

  {#snippet footer()}
    <div class="cx-ftfoot">
      {#if !singleFile}
        <Button variant="ghost" disabled={loading || saving} onclick={reset}>
          <RotateCcw size="1em" />
          {$_("filetypes.reset")}
        </Button>
        {#if changes > 0}
          <span class="n">{$_("filetypes.changes", { values: { n: changes } })}</span>
        {/if}
      {/if}
      <span class="sp"></span>
      <Button variant="muted" disabled={saving} onclick={() => (open = false)}>
        {$_("common.cancel")}
      </Button>
      {#if !singleFile}
        <Button variant="primary" loading={saving} disabled={changes === 0} onclick={submit}>
          {$_("common.save")}
        </Button>
      {/if}
    </div>
  {/snippet}
</Modal>
