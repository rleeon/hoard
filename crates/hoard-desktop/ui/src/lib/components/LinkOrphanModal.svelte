<script lang="ts">
  /**
   * The "link to this machine" dialog for a cloud orphan: a save that lives in the
   * cloud from ANOTHER machine, with no local folder here.
   *
   * The folder picker used to be the only way through, even when detection
   * already knew where the game saves on this machine. So the offer is now, in
   * order:
   *
   * 1. Folders detected for THIS slug, one click, no thinking.
   * 2. Any other game detected here, pickable by NAME. The slug match is exact,
   *    and two machines routinely slug one game differently (a Steam copy on
   *    one side, a loose install on the other): before this, that difference
   *    dumped the user into the file manager to hand-find a folder Hoard had
   *    already found. Best name match comes first and is badged.
   * 3. The folder picker, still there for what detection genuinely missed.
   * 4. The path itself, typed or pasted. The picker hides dotted folders, where
   *    most saves are on Linux, it is hard to use from a Steam Deck in Game Mode,
   *    and it cannot point at a folder the game has not made yet.
   *
   * A cold cache (never scanned, the case for anyone who never turned automatic
   * mode on) is deliberately NOT rendered as "nothing found": we don't
   * know, so we offer the scan.
   *
   * Adopting is the parent's job (`onPick`): Library.svelte owns the toast and
   * the tracked-list refresh, and this modal shouldn't fork that.
   */
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { FolderOpen, Radar, Search, TriangleAlert } from "@lucide/svelte";
  import { tick } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "./PathLink.svelte";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import {
    detectedPathsForGame,
    homeOfSharedSave,
    scanLibrary,
    type Confidence,
    type DetectionReport,
    type LinkCandidate,
    type LocalDetection,
    type TrackedSave,
  } from "../api";
  import { toastError } from "../stores/toasts";

  type Props = {
    open: boolean;
    orphan: TrackedSave | null;
    /** The game's name as the page shows it. The row only carries the slug,
     *  and "anno-1800" is not what anyone calls the game. */
    name?: string;
    /** Folders this machine already tracks, dropped from the candidate list so
     *  two saves can't end up backing up one folder. */
    trackedPaths?: string[];
    onClose: () => void;
    onPick: (path: string) => void;
    /** Lets Library.svelte adopt the report from an in-modal scan instead of
     *  leaving its own cards stale. */
    onScanned?: (report: DetectionReport) => void;
  };
  let {
    open,
    orphan,
    name,
    trackedPaths = [],
    onClose,
    onPick,
    onScanned,
  }: Props = $props();

  let detection = $state<LocalDetection | null>(null);
  let loading = $state(false);
  let scanning = $state(false);
  let search = $state("");
  let typed = $state("");
  /** The game was not found in the folder picked for it: a save that shares its
   *  folder, called something else here. The user has the last word on the name. */
  let notThere = $state(false);
  let linking = $state(false);
  let typedForm = $state<HTMLFormElement | null>(null);
  // Windows' "Copy as path" puts quotes around it.
  const typedPath = $derived(typed.trim().replace(/^"(.*)"$/, "$1"));

  // `null` scanned_at = no cache at all. Distinct from "scanned and found
  // nothing", which is a real answer and only earns the picker.
  const gameName = $derived(name ?? orphan?.game_slug ?? "");
  const neverScanned = $derived(detection !== null && detection.scanned_at === null);
  const paths = $derived(detection?.paths ?? []);
  const candidates = $derived(detection?.candidates ?? []);

  // Already sorted by the agent (affinity, then name); search only filters.
  const shown = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q) return candidates;
    return candidates.filter(
      (c) =>
        c.display_name.toLowerCase().includes(q) ||
        c.game_slug.toLowerCase().includes(q),
    );
  });

  // Re-query whenever a different orphan opens the modal. Cheap: the command
  // is an in-memory cache lookup, no scan.
  $effect(() => {
    if (open && orphan) {
      void load(orphan.game_slug);
    } else if (!open) {
      detection = null;
      search = "";
      typed = "";
      notThere = false;
    }
  });

  /** An emulator's game goes to its own files in the folder, never to the
   *  whole of it. `emu-` is what those saves are filed under. */
  async function choose(path: string) {
    if (!orphan || linking) return;
    if (!orphan.game_slug.startsWith("emu-")) {
      onPick(path);
      return;
    }
    linking = true;
    const home = await homeOfSharedSave(orphan.save_id, path).catch(() => null);
    linking = false;
    if (home && !home.found) {
      typed = home.path;
      notThere = true;
      await tick();
      typedForm?.scrollIntoView({ block: "nearest" });
      return;
    }
    onPick(home?.path ?? path);
  }

  async function load(slug: string) {
    loading = true;
    try {
      detection = await detectedPathsForGame(slug, trackedPaths);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
      detection = null;
    } finally {
      loading = false;
    }
  }

  /** Cold cache: run the normal sweep, then re-read what it found for us. */
  async function scan() {
    if (!orphan || scanning) return;
    scanning = true;
    try {
      const report = await scanLibrary();
      onScanned?.(report);
      detection = await detectedPathsForGame(orphan.game_slug, trackedPaths);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      scanning = false;
    }
  }

  /** Picking a game links its strongest save folder, the same one automatic
   *  tracking would have chosen. */
  function pickGame(c: LinkCandidate) {
    if (c.paths.length > 0) void choose(c.paths[0].path);
  }

  async function pickOther() {
    if (!orphan) return;
    try {
      const result = await openDialog({
        directory: true,
        multiple: false,
        // Land on the strongest detected folder when we have one, so "otra
        // carpeta" starts next door instead of at Documents.
        defaultPath: paths[0]?.path || undefined,
        title: $_("library.pick_folder_title", {
          values: { name: gameName },
        }),
      });
      if (typeof result === "string" && result.length > 0) await choose(result);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  function confidenceLabel(c: Confidence): string {
    return c === "high"
      ? $_("library.high")
      : c === "medium"
        ? $_("library.medium")
        : $_("library.low");
  }

</script>

<Modal
  {open}
  title={$_("library.link_to_machine")}
  description={orphan
    ? $_("library.link_modal_desc", { values: { name: gameName } })
    : undefined}
  {onClose}
>
  <div class="cx-mstack">
    {#if loading}
      <p class="note">{$_("library.link_loading")}</p>
    {:else}
      {#if paths.length > 0}
        <div class="cx-grp">{$_("library.link_detected_heading")}</div>
        {#each paths as p (p.path)}
          <button type="button" class="cx-row cx-opt" onclick={() => choose(p.path)}>
            <div class="min-w-0 flex-1">
              <div class="rd mono truncate"><PathLink path={p.path} nested /></div>
            </div>
            <span class="cx-tag shrink-0 {p.confidence === 'medium' ? 'warn' : ''}">
              {confidenceLabel(p.confidence)}
            </span>
          </button>
        {/each}
        <p class="note">{$_("library.link_detected_hint")}</p>
      {:else if neverScanned}
        <div class="cx-row warn cx-notice">
          <div class="min-w-0 flex-1">
            <div class="rd">{$_("library.link_never_scanned")}</div>
          </div>
          <div class="rc">
            <Button variant="muted" onclick={scan} loading={scanning}>
              {#if !scanning}<Radar size="1.05em" />{/if}
              {scanning
                ? $_("library.link_scanning")
                : $_("library.link_scan_button")}
            </Button>
          </div>
        </div>
      {:else}
        <div class="cx-row warn cx-notice">
          <div class="min-w-0 flex-1">
            <div class="rt"><TriangleAlert size="1em" />{$_("library.link_none_title")}</div>
            <div class="rd">{$_("library.link_no_detection")}</div>
          </div>
        </div>
      {/if}

      <!-- Pick the GAME, not the folder. Shown whenever this machine has
           anything else detected, alongside an exact-slug hit too, because
           the exact hit can still be the wrong game. -->
      {#if candidates.length > 0}
        <div class="cx-grp">
          {paths.length > 0
            ? $_("library.link_pick_other_game")
            : $_("library.link_pick_game_heading")}
        </div>

        <!-- The search box only earns its space once scanning the list by eye
             stops being realistic. -->
        {#if candidates.length > 6}
          <label class="cx-field">
            <span class="sr-only">{$_("library.link_search_games")}</span>
            <div class="relative">
              <Search
                size="1.05em"
                class="pointer-events-none absolute left-[calc(var(--u)*16)] top-1/2 -translate-y-1/2 text-[var(--ink3)]"
              />
              <input
                type="text"
                class="cx-input w-full pl-[calc(var(--u)*42)]"
                style="font-family: inherit"
                bind:value={search}
                placeholder={$_("library.link_search_games")}
              />
            </div>
          </label>
        {/if}

        {#if shown.length === 0}
          <p class="note">{$_("library.link_no_game_matches")}</p>
        {:else}
          <div class="cx-mstack max-h-[calc(var(--u)*280)] overflow-y-auto">
            {#each shown as c (c.game_slug)}
              <button type="button" class="cx-row cx-opt" onclick={() => pickGame(c)}>
                <div class="min-w-0 flex-1">
                  <div class="rt truncate">{c.display_name}</div>
                  <div class="rd mono truncate"><PathLink path={c.paths[0]?.path} nested /></div>
                </div>
                {#if c.affinity >= 2}
                  <span class="cx-tag shrink-0">{$_("library.link_same_name")}</span>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
        <p class="note">{$_("library.link_pick_game_hint")}</p>
      {/if}

      {#if notThere}
        <div class="cx-row warn cx-notice">
          <div class="min-w-0 flex-1">
            <div class="rt"><TriangleAlert size="1em" />{$_("shared.not_here_title", { values: { name: gameName } })}</div>
            <div class="rd">{$_("shared.not_here_body")}</div>
          </div>
        </div>
      {/if}
      <form
        bind:this={typedForm}
        class="flex items-end gap-[calc(var(--u)*10)]"
        onsubmit={(e) => {
          e.preventDefault();
          if (typedPath) void choose(typedPath);
        }}
      >
        <div class="min-w-0 flex-1">
          <Input
            label={$_("history.save_folder_label")}
            bind:value={typed}
            placeholder={$_("manual.folder_placeholder")}
            spellcheck="false"
            autocomplete="off"
          />
        </div>
        <Button type="submit" variant="muted" disabled={!typedPath}>{$_("console.link")}</Button>
      </form>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={onClose}>
      {$_("common.cancel")}
    </Button>
    <!-- With something detected on offer, that is the way forward and the
         picker is the escape hatch; with nothing, the picker is the only way
         forward and takes the brighter look. -->
    <Button
      variant={paths.length > 0 || candidates.length > 0
        ? "secondary"
        : "primary"}
      onclick={pickOther}
    >
      <FolderOpen size="1.05em" />
      {$_("library.link_other_folder")}
    </Button>
  {/snippet}
</Modal>
