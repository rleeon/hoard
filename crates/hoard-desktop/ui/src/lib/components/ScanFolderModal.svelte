<script lang="ts">
  /**
   * "Scan folder" dialog, the single answer to "point Hoard at a folder".
   *
   * Two modes, one flow:
   *
   * * **add** (no `target`): the Library's own scan-folder button. Every
   *   save-like dir found is listed as "found <Game> here, track it?" and
   *   tracks through the normal `addGameToTracking`.
   * * **target** (`target` set): the same scan, but for ONE known game, "track
   *   this game with another folder" and "no save folder yet". Picking a row
   *   hands the path back through `onPick` instead of creating a game, and the
   *   header keeps the explanation of why Hoard has no path plus the Steam
   *   install dir, which is exactly the folder worth scanning first (so we
   *   scan it on open, no clicks).
   *
   * The backend walk (`scan_folder`) does not apply the periodic scan's
   * precision gate, the user pointing at a folder IS the evidence, so what
   * comes back is everything under there that holds data, including the folder
   * itself when that's the save folder.
   */
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { FolderOpen, Check, Plus, Search } from "@lucide/svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "./PathLink.svelte";
  import PathText from "./PathText.svelte";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Cover from "./Cover.svelte";
  import SharedGames from "./SharedGames.svelte";
  import {
    scanFolder,
    addGameToTracking,
    sharedFolderGames,
    type Confidence,
    type DetectedGame,
    type LooseGame,
  } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  /** The game a target-mode scan is looking for a folder for. */
  export type ScanTarget = {
    slug: string;
    display_name: string;
    /** Steam's install dir, when known, scanned on open. */
    install_dir?: string | null;
    /** Folder already detected/tracked for this game; seeds the picker. */
    seed_path?: string | null;
    steam_app_id?: number | null;
    /** No save folder detected at all, the case the explanation is about. */
    no_paths?: boolean;
  };

  type Props = {
    open: boolean;
    onClose: () => void;
    onAdded: (save: import("../api").TrackedSave) => void;
    target?: ScanTarget | null;
    onPick?: (path: string) => void;
  };
  let { open, onClose, onAdded, target = null, onPick }: Props = $props();

  let folder = $state("");
  let scanning = $state(false);
  let scanned = $state(false);
  let results = $state<DetectedGame[]>([]);
  // Slugs currently being tracked / already tracked this session, so a row's
  // button shows progress and can't be double-submitted.
  let trackingSlug = $state<string | null>(null);
  let addedSlugs = $state<string[]>([]);
  // The games of a folder several share, each offered on its own. The scan sees
  // that folder as one game, so its row gives way to them.
  let shared = $state<LooseGame[]>([]);
  let sharedList = $state<SharedGames | null>(null);
  let chosenShared = $state(0);
  let addingShared = $state(false);

  async function addShared() {
    addingShared = true;
    const added = await sharedList?.add();
    addingShared = false;
    if (!added) return;
    for (const save of added) onAdded(save);
    close();
  }

  // With no folder detected, it opens already scanning the install directory:
  // showing that path served exactly to make the user go and look whether the save
  // is there, and making them click twice more is laziness nobody needs. With a
  // folder already detected nothing is scanned on its own, since what is being
  // looked for is ANOTHER one, so the known folder only seeds the picker.
  let autoScanned = $state(false);
  $effect(() => {
    if (!open) {
      autoScanned = false;
      return;
    }
    if (autoScanned || !target) return;
    autoScanned = true;
    if (target.no_paths && target.install_dir) {
      folder = target.install_dir;
      void runScan();
    }
  });

  async function pickFolder() {
    try {
      const result = await openDialog({
        directory: true,
        multiple: false,
        // Opens the picker WHERE we already know the game saves, so browsing
        // starts from there rather than from Documents.
        defaultPath: folder || target?.seed_path || undefined,
        title: $_("scan_folder.pick"),
      });
      if (typeof result === "string" && result.length > 0) {
        folder = result;
        await runScan();
      }
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  async function scanPath(path: string) {
    folder = path;
    await runScan();
  }

  async function runScan() {
    if (folder.trim().length === 0 || scanning) return;
    scanning = true;
    scanned = false;
    results = [];
    addedSlugs = [];
    shared = [];
    try {
      const path = folder.trim();
      const [found, games] = await Promise.all([
        scanFolder(path),
        target ? [] : sharedFolderGames(path).catch(() => []),
      ]);
      const dirs = new Set(games.map((g) => g.path.slice(0, -g.stem.length - 3)));
      shared = games;
      results = found.filter((g) => !dirs.has(g.found_paths[0]));
      scanned = true;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      scanning = false;
    }
  }

  /** Row action. In target mode the path goes back to the caller; in add mode
   *  it becomes a new tracked game. */
  async function choose(game: DetectedGame) {
    const path = game.found_paths[0];
    if (!path) return;
    // Only the game that was being looked for comes back as "its folder". A result
    // for ANOTHER game is that other game's folder: binding it to the target wrote a
    // permanent manual override (`device.json`, which survives everything) and left
    // the real owner unable to track its own. Aug 2026: Horizon Forbidden West ended
    // up pointing at Surviving Mars's folder. It is added as what it is.
    if (target && game.slug === target.slug) {
      usePath(path);
      return;
    }
    if (trackingSlug !== null) return;
    trackingSlug = game.slug;
    try {
      const saved = await addGameToTracking({
        game_slug: game.slug,
        local_path: path,
        display_name: game.display_name,
        steam_app_id: game.steam_app_id,
      });
      onAdded(saved);
      addedSlugs = [...addedSlugs, game.slug];
      toastSuccess(
        $_("manual.added_game", { values: { name: game.display_name } }),
      );
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      trackingSlug = null;
    }
  }

  /** Hand a path back to the caller (target mode) and close. */
  function usePath(path: string) {
    onPick?.(path);
    close();
  }

  /** In targeted mode, EVERY result that is not the game being looked for. The
   *  escape hatch is still there (the user may know something detection does not)
   *  but with a notice about whose folder it is. All of them and not the first: a
   *  parent folder can hold several games, and naming only one would suggest the
   *  others are out of the running. */
  const foreignOwners = $derived(
    target ? results.filter((g) => g.slug !== target.slug) : [],
  );

  /** True when the scanned folder is itself among the results **for the game we
   *  were sent here for**, only then does its row already hand the folder over
   *  (`usePath`), and only then is the "use the folder as-is" escape hatch a
   *  duplicate.
   *
   *  A row for a DIFFERENT game is not a duplicate, and treating it as one is
   *  how a second folder ended up tracked as its own game: point the picker at
   *  `Desktop\saves` for Factorio, attribution names that exact folder after
   *  something else, the escape hatch disappears, and the only thing left to
   *  click tracks it under the foreign slug. The row and the escape hatch do
   *  opposite things, track it as its own game, or give it to the target,
   *  so one can never stand in for the other. */
  const folderInResults = $derived(
    results.some(
      (g) =>
        g.found_paths[0] === folder.trim() && (!target || g.slug === target.slug),
    ),
  );

  function confidenceLabel(c: Confidence): string {
    return c === "high"
      ? $_("library.high")
      : c === "medium"
        ? $_("library.medium")
        : $_("library.low");
  }

  function reset() {
    folder = "";
    scanning = false;
    scanned = false;
    results = [];
    trackingSlug = null;
    addedSlugs = [];
    shared = [];
  }

  function close() {
    reset();
    onClose();
  }
</script>

<Modal
  {open}
  title={target
    ? $_("scan_folder.target_title", { values: { name: target.display_name } })
    : $_("scan_folder.title")}
  description={target ? undefined : $_("scan_folder.description")}
  onClose={close}
>
  <div class="cx-mstack">
    {#if target}
      <!-- Why there is no folder, and where the game is installed: the install
           hint is what lets someone go and look for themselves. -->
      {#if target.no_paths}
        <p>
          {$_("library.no_save_alert_body", {
            values: { name: target.display_name },
          })}
        </p>
      {/if}
      {#if target.install_dir}
        <div class="cx-row">
          <div class="min-w-0 flex-1">
            <div class="rd mono">
              <PathText
                text={$_("library.no_save_alert_install_hint", {
                  values: { path: target.install_dir },
                })}
                paths={[target.install_dir]}
              />
            </div>
          </div>
          <div class="rc">
            <Button
              variant="muted"
              onclick={() => scanPath(target.install_dir ?? "")}
              disabled={scanning}
            >
              <Search size="1.05em" />
              {$_("scan_folder.scan_install_dir")}
            </Button>
          </div>
        </div>
      {/if}
    {/if}

    <div class="cx-row">
      <div class="min-w-0 flex-1">
        <div class="rt">{$_("scan_folder.folder")}</div>
        {#if folder}
          <div class="rd mono truncate"><PathLink path={folder} /></div>
        {:else}
          <div class="rd">{$_("scan_folder.none")}</div>
        {/if}
      </div>
      <div class="rc">
        <Button variant={folder ? "muted" : "primary"} onclick={pickFolder} loading={scanning}>
          <FolderOpen size="1.05em" />
          {folder ? $_("scan_folder.change") : $_("scan_folder.pick")}
        </Button>
      </div>
    </div>

    {#if shared.length > 0}
      <SharedGames bind:this={sharedList} bind:chosen={chosenShared} games={shared} disabled={addingShared} />
    {/if}

    {#if scanning}
      <p class="note">{$_("scan_folder.scanning")}</p>
    {:else if scanned && results.length === 0 && shared.length === 0}
      <p class="note">{$_("scan_folder.empty")}</p>
    {:else if results.length > 0}
      <div class="cx-grp">
        {$_("scan_folder.found", { values: { count: results.length } })}
      </div>
      <div class="cx-mstack max-h-[calc(var(--u)*320)] overflow-y-auto">
        {#each results as game (game.slug + game.found_paths[0])}
          {@const isAdded = addedSlugs.includes(game.slug)}
          <div class="cx-row">
            <Cover
              appId={game.steam_app_id ?? undefined}
              slug={game.slug}
              name={game.display_name}
              class="h-[calc(var(--u)*40)] w-[calc(var(--u)*40)] shrink-0 rounded-[calc(var(--u)*10)]"
            />
            <div class="min-w-0 flex-1">
              <div class="rt flex items-center">
                <span class="truncate">{game.display_name}</span>
                <span class="cx-tag shrink-0 {game.confidence === 'medium' ? 'warn' : ''}">
                  {confidenceLabel(game.confidence)}
                </span>
              </div>
              <div class="rd mono truncate"><PathLink path={game.found_paths[0]} /></div>
            </div>
            <div class="rc">
              {#if isAdded}
                <span class="cx-tag"><Check size="1em" class="mr-1 inline" />{$_("scan_folder.tracked")}</span>
              {:else}
                <Button
                  variant="secondary"
                  onclick={() => choose(game)}
                  loading={trackingSlug === game.slug}
                  disabled={trackingSlug !== null}
                >
                  <Plus size="1.05em" />
                  {target && game.slug === target.slug
                    ? $_("scan_folder.use")
                    : $_("scan_folder.track")}
                </Button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {:else if target}
      <p class="note">{$_("scan_folder.hint")}</p>
    {/if}

    <!-- The targeted mode's way out: the user knows which folder it is even
         when the scan does not propose it. Without this, swapping the system
         picker for this dialog would take a capability away. -->
    {#if target && folder && !folderInResults}
      <button type="button" class="cx-row cx-opt" onclick={() => usePath(folder.trim())}>
        <div class="min-w-0 flex-1">
          <div class="rt">{$_("scan_folder.use_as_is")}</div>
          <div class="rd mono truncate"><PathLink path={folder} nested /></div>
          {#if foreignOwners.length > 0}
            <div class="rd text-[var(--warn)]">
              {$_("scan_folder.belongs_to_other", {
                values: {
                  name: foreignOwners.map((g) => g.display_name).join(", "),
                },
              })}
            </div>
          {/if}
        </div>
      </button>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={close}>
      {$_("common.close")}
    </Button>
    {#if shared.length > 0}
      <Button onclick={addShared} loading={addingShared} disabled={chosenShared === 0}>
        {#if !addingShared}<Plus size="1.05em" />{/if}
        {$_("shared.add", { values: { n: chosenShared } })}
      </Button>
    {/if}
  {/snippet}
</Modal>
