<script lang="ts">
  /**
   * "Manual track" dialog (Hoard free).
   *
   * Two things Hoard can't auto-detect, tracked by hand through one modal:
   *
   *  - **Game**, a game the catalog/Steam scan misses (indie, DRM-free, odd
   *    install). The user names it and points at its save folder; play-detection
   *    falls back to the slug, or to pinned processes if they add them.
   *  - **Emulator**, no storefront/manifest entry at all, so we also collect
   *    the emulator's executable(s) to know when the user is "playing". Presets
   *    pre-fill folder + processes for the common ones.
   *
   * Both track through the normal `addGameToTracking`. Emulator saves carry an
   * `emu-<id>` slug and pin `backup_only` so Hoard never restores the cloud copy
   * over an in-progress local save; games carry a plain slug. Kept as its own
   * component so none of this touches the detection flow in Library.svelte.
   */
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { FolderOpen, Plus, X, Check, Cpu } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import Input from "./Input.svelte";
  import Select from "./Select.svelte";
  import SharedGames from "./SharedGames.svelte";
  import { glide } from "../../console/glide";
  import {
    listEmulatorPresets,
    listEmulatorTitles,
    listRunningProcesses,
    addGameToTracking,
    adviseTrackFolder,
    sharedFolderGames,
    type LooseGame,
    type EmulatorPreset,
    type FolderAdvice,
    type EmulatorTitle,
    type RunningProcess,
    type TrackedSave,
  } from "../api";
  import { toastError, toastSuccess } from "../stores/toasts";

  type Props = {
    open: boolean;
    onClose: () => void;
    onAdded: (save: TrackedSave) => void;
  };
  let { open, onClose, onAdded }: Props = $props();

  type Mode = "game" | "emulator";
  let mode = $state<Mode>("game");

  // --- Game mode ---------------------------------------------------------
  let gameName = $state("");

  // --- Emulator mode -----------------------------------------------------
  let presets = $state<EmulatorPreset[]>([]);
  let loadingPresets = $state(false);
  // "" = nothing chosen yet, "custom" = an emulator not in the catalog.
  let selectedId = $state("");
  let customName = $state("");

  // Games found inside the emulator's folder, when its tree can be split per title.
  // Picking them is offered because the intermediate level carries a profile id
  // generated per install: copying the whole tree leaves the save hanging off a
  // profile the other machine's emulator has never seen, and it rejects it. The
  // title's folder is the part both installs do agree on.
  //
  // An empty list after searching means the tree does not have the expected shape;
  // the root is then added as it is, as always. A guess that missed would leave the
  // user with nothing, which is worse than the problem this solves.
  let titles = $state<EmulatorTitle[]>([]);
  let chosenTitles = $state<Set<string>>(new Set());
  let scanningTitles = $state(false);
  let scannedTitles = $state(false);
  // The name the user gives each title, by path. The folder is named with the
  // console's id (`0100152000022000`) and there is no way to translate it: the
  // manifest Hoard uses is Steam's and knows nothing about the Switch. So it is
  // asked, once, at the only moment the user has the list in front of them and knows
  // which is which.
  //
  // **The name does not go into the slug.** The slug is formed from the id, which is
  // identical on both machines; if it depended on what somebody types, the same game
  // would be tracked twice the moment it was spelled differently on the other PC.
  let titleNames = $state<Record<string, string>>({});

  // --- Shared ------------------------------------------------------------
  let folder = $state("");
  let procs = $state<string[]>([]);
  let manualProc = $state("");
  // Emulators default to backup-only (never restore over an in-progress save);
  // plain games sync normally unless the user opts in.
  let backupOnly = $state(true);

  let running = $state<RunningProcess[]>([]);
  let detected = $state(false);
  let detecting = $state(false);
  let submitting = $state(false);

  const isEmulator = $derived(mode === "emulator");
  const selectedPreset = $derived(
    presets.find((p) => p.id === selectedId) ?? null,
  );
  const isCustom = $derived(selectedId === "custom");
  const splitsPerTitle = $derived(selectedPreset?.splits_per_title ?? false);
  // AnyPS5 is no emulator: each game is a program of its own, which brings its name
  // and is told by its folder. There is only the folder to ask for.
  const ownPrograms = $derived(splitsPerTitle && selectedPreset?.processes.length === 0);
  // One row per game: one that keeps two folders of saves is still one.
  const titleRows = $derived.by(() => {
    const rows = new Map<string, EmulatorTitle[]>();
    for (const t of titles) rows.set(t.slug ?? t.path, [...(rows.get(t.slug ?? t.path) ?? []), t]);
    return [...rows.values()];
  });
  const chosenRows = $derived(titleRows.filter((row) => chosenTitles.has(row[0].path)).length);
  // The first folder found pre-fills the field; the rest (a Flatpak next to a
  // native install, a portable copy on another drive) stay one click away
  // instead of hidden.
  const otherFolders = $derived(
    isEmulator && selectedPreset && selectedPreset.save_paths.length > 1
      ? selectedPreset.save_paths.filter((p) => p !== folder.trim())
      : [],
  );
  // Game mode needs a name + folder; emulator mode also needs a chosen
  // emulator and at least one process (no catalog to derive it from).
  const canSubmit = $derived(
    isEmulator
      ? selectedId.length > 0 &&
          folder.trim().length > 0 &&
          (ownPrograms ? chosenRows > 0 : procs.length > 0) &&
          (!isCustom || customName.trim().length > 0)
      : gameName.trim().length > 0 && folder.trim().length > 0,
  );

  // Lazy-load the emulator catalog the first time it's needed.
  $effect(() => {
    if (open && isEmulator && presets.length === 0 && !loadingPresets) {
      void loadPresets();
    }
  });

  function pickMode(m: Mode) {
    if (m === mode) return;
    mode = m;
    // Switching intent shouldn't carry the other mode's fields over.
    folder = "";
    procs = [];
    running = [];
    detected = false;
    selectedId = "";
    customName = "";
    backupOnly = m === "emulator";
    clearTitles();
  }

  function clearTitles() {
    titles = [];
    chosenTitles = new Set();
    titleNames = {};
    scanningTitles = false;
    scannedTitles = false;
  }

  async function scanTitles() {
    const path = folder.trim();
    if (!selectedId || !path || scanningTitles) return;
    scanningTitles = true;
    try {
      const found = await listEmulatorTitles(selectedId, path);
      if (folder.trim() !== path) return;
      titles = found;
      // All ticked: somebody looking for their games wants them, and unticking is
      // faster than ticking ten.
      chosenTitles = new Set(titles.map((t) => t.path));
      scannedTitles = true;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      scanningTitles = false;
    }
  }

  // Nothing else to ask for them, so their games are listed as the folder is chosen.
  $effect(() => {
    const path = folder.trim();
    if (!ownPrograms || !path) return;
    const timer = setTimeout(() => {
      clearTitles();
      void scanTitles();
    }, 400);
    return () => clearTimeout(timer);
  });

  function toggleRow(row: EmulatorTitle[]) {
    const next = new Set(chosenTitles);
    const on = next.has(row[0].path);
    for (const t of row) {
      if (on) next.delete(t.path);
      else next.add(t.path);
    }
    chosenTitles = next;
  }

  async function loadPresets() {
    loadingPresets = true;
    try {
      presets = await listEmulatorPresets();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      loadingPresets = false;
    }
  }

  /** Pre-fill folder + processes from the chosen catalog entry. */
  function onSelect() {
    if (selectedPreset) {
      procs = [...selectedPreset.processes];
      folder = selectedPreset.save_paths[0] ?? "";
    } else {
      // "Otro…", start blank, let the user fill everything in.
      procs = [];
      folder = "";
    }
    running = [];
    detected = false;
    clearTitles();
  }

  async function pickFolder() {
    try {
      const result = await openDialog({
        directory: true,
        multiple: false,
        defaultPath: folder || undefined,
        title: $_("emulators.folder_label"),
      });
      if (typeof result === "string" && result.length > 0) folder = result;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    }
  }

  async function detect() {
    detecting = true;
    try {
      running = await listRunningProcesses();
      detected = true;
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      detecting = false;
    }
  }

  function addProc(name: string) {
    const n = name.trim();
    if (n.length === 0) return;
    if (procs.some((p) => p.toLowerCase() === n.toLowerCase())) return;
    procs = [...procs, n];
  }

  function addManualProc() {
    addProc(manualProc);
    manualProc = "";
  }

  function removeProc(name: string) {
    procs = procs.filter((p) => p !== name);
  }

  // What the chosen folder really is (an install, an installer, a whole Wine
  // prefix) and better folders when Hoard knows them. Advice only: the add
  // goes ahead either way, since some games do save inside their install.
  let advice = $state<FolderAdvice | null>(null);
  $effect(() => {
    const path = folder.trim();
    const slug = isEmulator
      ? isCustom
        ? `emu-${slugify(customName)}`
        : `emu-${selectedId}`
      : slugify(gameName);
    advice = null;
    // Their games are inside: that it is no folder of saves is known already.
    if (!path || ownPrograms) return;
    const timer = setTimeout(async () => {
      try {
        const got = await adviseTrackFolder(path, slug || undefined);
        if (folder.trim() === path) advice = got;
      } catch {
        // A folder that can't be read yet (still being typed) says nothing.
      }
    }, 400);
    return () => clearTimeout(timer);
  });

  // A folder where several games keep their saves loose: each is offered as a
  // save of its own, since kept as one, restoring a game undoes the others.
  let shared = $state<LooseGame[]>([]);
  let sharedList = $state<SharedGames | null>(null);
  let chosenShared = $state(0);
  $effect(() => {
    const path = folder.trim();
    shared = [];
    if (!path || splitsPerTitle) return;
    const timer = setTimeout(async () => {
      const got = await sharedFolderGames(path).catch(() => []);
      if (folder.trim() === path) shared = got;
    }, 400);
    return () => clearTimeout(timer);
  });

  async function addShared() {
    if (submitting) return;
    submitting = true;
    const added = await sharedList?.add();
    submitting = false;
    if (!added) return;
    for (const save of added) onAdded(save);
    close();
  }

  function slugify(s: string): string {
    return s
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
  }

  function reset() {
    mode = "game";
    gameName = "";
    selectedId = "";
    customName = "";
    folder = "";
    procs = [];
    manualProc = "";
    backupOnly = true;
    running = [];
    detected = false;
    clearTitles();
  }

  function close() {
    reset();
    onClose();
  }

  async function submit() {
    if (!canSubmit || submitting) return;
    submitting = true;
    try {
      let slug: string;
      let display: string;
      if (isEmulator) {
        slug = isCustom ? `emu-${slugify(customName)}` : `emu-${selectedId}`;
        display = isCustom
          ? customName.trim()
          : (selectedPreset?.display_name ?? selectedId);
      } else {
        display = gameName.trim();
        slug = slugify(display);
      }

      // The chosen titles: one entry per game rather than one for the whole tree.
      // They all share the emulator's executable, so they are marked as a shared
      // process: otherwise starting the emulator would count as playing all ten at
      // once, inventing hours on nine saves and vetoing their sync with nobody
      // having touched them.
      const picked = titles.filter((t) => chosenTitles.has(t.path));
      if (isEmulator && picked.length > 0) {
        let last = null;
        for (const t of picked) {
          const named = (titleNames[t.path] ?? "").trim();
          last = await addGameToTracking({
            // The id, not the name: it is what both machines call the same.
            game_slug: t.slug ?? `${slug}-${t.title_id.toLowerCase()}`,
            local_path: t.path,
            display_name: t.name ?? (named || `${display} — ${t.title_id}`),
            preset: backupOnly && !ownPrograms ? "backup_only" : undefined,
            processes: ownPrograms ? undefined : procs,
            shared_processes: !ownPrograms,
          });
          onAdded(last);
        }
        toastSuccess(
          $_("emulators.titles_selected", { values: { count: chosenRows } }),
        );
        reset();
        onClose();
        return;
      }

      const saved = await addGameToTracking({
        game_slug: slug,
        local_path: folder.trim(),
        display_name: display,
        preset: backupOnly ? "backup_only" : undefined,
        // Empty process list ⇒ derive play-detection from the slug (games);
        // emulators always carry at least one (enforced by canSubmit).
        processes: procs.length > 0 ? procs : undefined,
        // Dolphin runs GameCube and Wii games and keeps their saves apart: without
        // this, a Wii session would count as playing the GameCube cards too.
        shared_processes:
          isEmulator && !isCustom && (selectedPreset?.shares_executable ?? false),
      });
      onAdded(saved);
      toastSuccess(
        isEmulator
          ? $_("emulators.added", { values: { name: display } })
          : $_("manual.added_game", { values: { name: display } }),
      );
      reset();
      onClose();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      submitting = false;
    }
  }
</script>

<Modal
  {open}
  title={$_("manual.title")}
  description={isEmulator
    ? $_("emulators.description")
    : $_("manual.description_game")}
  onClose={close}
>
  <div class="cx-mstack gap-[calc(var(--u)*16)]">
    <div class="cx-seg" role="group" use:glide>
      <button type="button" aria-pressed={mode === "game"} onclick={() => pickMode("game")}>
        {$_("manual.mode_game")}
      </button>
      <button type="button" aria-pressed={mode === "emulator"} onclick={() => pickMode("emulator")}>
        {$_("manual.mode_emulator")}
      </button>
    </div>

    {#if isEmulator}
      <div class="cx-inp">
        <label for="emu-select">{$_("emulators.choose")}</label>
        <Select
          id="emu-select"
          size="lg"
          class="w-full"
          bind:value={selectedId}
          onchange={onSelect}
          disabled={loadingPresets}
          placeholder={$_("emulators.choose_placeholder")}
          options={[
            ...presets.map((p) => ({ value: p.id, label: p.display_name, hint: p.system })),
            { value: "custom", label: $_("emulators.custom") },
          ]}
        />
      </div>

      {#if isCustom}
        <Input
          id="emu-custom-name"
          label={$_("emulators.custom_name_label")}
          bind:value={customName}
          placeholder={$_("emulators.custom_name_placeholder")}
        />
      {/if}
    {:else}
      <Input
        id="manual-game-name"
        label={$_("manual.game_name_label")}
        bind:value={gameName}
        placeholder={$_("manual.game_name_placeholder")}
      />
    {/if}

    {#if isEmulator ? selectedId.length > 0 : true}
      <div class="cx-inp">
        <label for="manual-folder">{$_("emulators.folder_label")}</label>
        <div class="flex gap-[calc(var(--u)*10)]">
          <Input
            id="manual-folder"
            class="min-w-0 flex-1"
            bind:value={folder}
            placeholder={$_(isEmulator ? "emulators.folder_placeholder" : "manual.folder_placeholder")}
          />
          <Button variant="muted" onclick={pickFolder}>
            <FolderOpen size="1.05em" />
            {$_("emulators.browse")}
          </Button>
        </div>
        <span class="hint">
          {ownPrograms
            ? $_("emulators.own_folder_hint")
            : isEmulator
              ? $_("emulators.folder_hint")
              : $_("manual.game_folder_hint")}
        </span>
        {#if otherFolders.length > 0}
          <div class="cx-row cx-notice mt-[calc(var(--u)*4)]">
            <div class="min-w-0 flex-1">
              <div class="rd !mt-0">{$_("emulators.other_folders")}</div>
              {#each otherFolders as p (p)}
                <button
                  type="button"
                  class="rd mono block break-all text-left text-[var(--ink)] underline decoration-[var(--ink3)] underline-offset-2 hover:decoration-[var(--ink)]"
                  onclick={() => (folder = p)}
                >
                  {p}
                </button>
              {/each}
            </div>
          </div>
        {/if}
        {#if shared.length > 0}
          <SharedGames bind:this={sharedList} bind:chosen={chosenShared} games={shared} disabled={submitting} />
        {/if}
        {#if advice && (advice.kind || advice.suggestions.length > 0)}
          <div class="cx-row warn cx-notice mt-[calc(var(--u)*4)]">
            <div class="min-w-0 flex-1">
              {#if advice.kind}
                <div class="rd !mt-0">
                  {$_(
                    advice.kind === "install" && advice.keeps_catalog_saves
                      ? "folderkind.install_catalog"
                      : `folderkind.${advice.kind}`,
                  )}
                </div>
              {/if}
              {#if advice.suggestions.length > 0}
                <div class="rd">{$_("folderkind.suggestions")}</div>
                {#each advice.suggestions as s (s)}
                  <button
                    type="button"
                    class="rd mono block text-left text-[var(--ink)] underline decoration-[var(--ink3)] underline-offset-2 hover:decoration-[var(--ink)]"
                    onclick={() => (folder = s)}
                  >
                    {s}
                  </button>
                {/each}
              {/if}
            </div>
          </div>
        {/if}
      </div>

      <!-- Games inside the console's tree. Only for the emulators whose middle
           level carries a per-install id: there, copying the whole root breaks
           the save on the other machine. -->
      {#if isEmulator && splitsPerTitle && folder.trim().length > 0}
        <div class="cx-inp">
          <label for="emu-titles-scan">{$_("emulators.titles_label")}</label>
          <span class="hint">{$_("emulators.titles_hint")}</span>
          {#if !scannedTitles}
            <Button
              id="emu-titles-scan"
              variant="muted"
              class="self-start"
              onclick={scanTitles}
              loading={scanningTitles}
            >
              {$_("emulators.titles_scan")}
            </Button>
          {:else if titles.length === 0}
            <span class="hint text-[var(--warn)]">{$_("emulators.titles_none")}</span>
          {:else}
            <div class="cx-mstack max-h-[calc(var(--u)*220)] gap-[calc(var(--u)*6)] overflow-y-auto">
              {#each titleRows as row (row[0].path)}
                {@const t = row[0]}
                <div class="cx-row !py-[calc(var(--u)*8)] !pl-[calc(var(--u)*16)]">
                  <input
                    type="checkbox"
                    checked={chosenTitles.has(t.path)}
                    onchange={() => toggleRow(row)}
                    aria-label={t.name ?? t.title_id}
                  />
                  {#if t.name}
                    <span class="rt min-w-0 flex-1 truncate">{t.name}</span>
                  {:else}
                    <input
                      type="text"
                      class="cx-input min-w-0 flex-1"
                      style="font-family: inherit"
                      placeholder={$_("emulators.titles_name_placeholder")}
                      disabled={!chosenTitles.has(t.path)}
                      bind:value={titleNames[t.path]}
                    />
                    <span class="rd mono !mt-0 shrink-0">{t.title_id}</span>
                  {/if}
                </div>
              {/each}
            </div>
            <span class="hint">
              {$_("emulators.titles_selected", {
                values: { count: chosenRows },
              })}
              {#if !ownPrograms}· {$_("emulators.titles_name_hint")}{/if}
            </span>
          {/if}
        </div>
      {/if}

      <!-- What is asked from here on is about the folder as one save. -->
      {#if shared.length === 0 && !ownPrograms}
      <div class="cx-inp">
        <label for="manual-proc">
          {isEmulator ? $_("emulators.processes_label") : $_("manual.processes_label_game")}
        </label>

        {#if procs.length > 0}
          <div class="flex flex-wrap gap-[calc(var(--u)*6)]">
            {#each procs as p (p)}
              <span class="cx-tag !ml-0 inline-flex items-center gap-[calc(var(--u)*4)] font-mono">
                {p}
                <button
                  type="button"
                  onclick={() => removeProc(p)}
                  aria-label={$_("emulators.remove_proc")}
                  class="grid text-[var(--ink3)] hover:text-[var(--ink)]"
                >
                  <X size="1em" />
                </button>
              </span>
            {/each}
          </div>
        {/if}

        <div class="flex flex-wrap gap-[calc(var(--u)*10)]">
          <Input
            id="manual-proc"
            class="min-w-0 flex-1"
            bind:value={manualProc}
            placeholder={$_("emulators.process_placeholder")}
            onkeydown={(e: KeyboardEvent) => {
              if (e.key === "Enter") {
                e.preventDefault();
                addManualProc();
              }
            }}
          />
          <Button
            variant="muted"
            onclick={addManualProc}
            disabled={manualProc.trim().length === 0}
          >
            <Plus size="1.05em" />
            {$_("emulators.add_proc")}
          </Button>
          <Button variant="muted" onclick={detect} loading={detecting}>
            {#if !detecting}<Cpu size="1.05em" />{/if}
            {detecting ? $_("emulators.detecting") : $_("emulators.detect")}
          </Button>
        </div>

        {#if detected && running.length === 0}
          <span class="hint">{$_("emulators.no_processes_found")}</span>
        {/if}
        {#if running.length > 0}
          <div class="cx-mstack max-h-[calc(var(--u)*200)] gap-[calc(var(--u)*6)] overflow-y-auto">
            {#each running as proc (proc.name)}
              {@const added = procs.some((p) => p.toLowerCase() === proc.name.toLowerCase())}
              <div class="cx-row !py-[calc(var(--u)*6)] !pl-[calc(var(--u)*18)] !pr-[calc(var(--u)*8)]">
                <div class="min-w-0 flex-1 truncate font-mono text-[calc(var(--u)*13)]">{proc.name}</div>
                <span class="cx-size shrink-0 tabular-nums">{proc.cpu.toFixed(0)}%</span>
                <button
                  type="button"
                  class="cx-btn ghost"
                  onclick={() => addProc(proc.name)}
                  disabled={added}
                  aria-label={$_("emulators.add_proc")}
                >
                  {#if added}<Check size="1.05em" />{:else}<Plus size="1.05em" />{/if}
                </button>
              </div>
            {/each}
          </div>
        {/if}
        <span class="hint">
          {isEmulator ? $_("emulators.processes_hint") : $_("manual.processes_hint_game")}
        </span>
      </div>

      <div class="cx-row">
        <div class="min-w-0 flex-1">
          <div class="rt">{$_("emulators.backup_only_label")}</div>
          <div class="rd">{$_("emulators.backup_only_hint")}</div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-sw"
            role="switch"
            aria-checked={backupOnly}
            aria-label={$_("emulators.backup_only_label")}
            onclick={() => (backupOnly = !backupOnly)}
          ></button>
        </div>
      </div>
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={close}>
      {$_("common.cancel")}
    </Button>
    {#if shared.length > 0}
      <Button variant="muted" onclick={submit} disabled={submitting || !canSubmit}>{$_("shared.whole")}</Button>
      <Button onclick={addShared} loading={submitting} disabled={chosenShared === 0}>
        {#if !submitting}<Plus size="1.05em" />{/if}
        {$_("shared.add", { values: { n: chosenShared } })}
      </Button>
    {:else}
      <Button onclick={submit} loading={submitting} disabled={!canSubmit}>
        {#if !submitting}<Plus size="1.05em" />{/if}
        {submitting ? $_("emulators.submitting") : $_("manual.submit")}
      </Button>
    {/if}
  {/snippet}
</Modal>
