<script lang="ts">
  /**
   * The game page's launch settings, one tab at a time: Actions (the cloud
   * first, programs before and after, the install folder), Launch (what opens
   * it, its arguments, Hoard in front of it in Steam), Compatibility (prefixes,
   * Proton) and Performance (GameMode, MangoHud, FPS, gamescope).
   *
   * The service keeps all of it (`hoard launch`); this only shows and asks.
   * Steam overwrites its files on exit, so a change to Steam's side while it
   * is open waits for it to close: the service makes it then, and its row says
   * so and offers to close Steam now. A game its own
   * launcher opens (Heroic, Lutris, Epic) gets none of the options that go
   * around the game: that launcher starts it, not Hoard.
   */
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { isWindows } from "../../lib/os";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { FolderOpen } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import type { Compat, GameLaunch, LaunchConfig, LaunchFinding, ProtonFlags } from "../../lib/api";
  import Stepper from "../settings/Stepper.svelte";
  import { openSettings } from "../settings/open";
  import { toastError, toastInfo } from "../../lib/stores/toasts";
  import { openExternal } from "../../lib/stores/cloud";
  import { formatBytes } from "../../lib/utils/format";
  import { Intent } from "../intent.svelte";
  import Dialog from "../Dialog.svelte";

  let {
    section,
    gl,
    tracked,
    onchange,
  }: {
    section: "actions" | "launch" | "compat" | "perf";
    gl: GameLaunch;
    /** The game has saves on this machine: the cloud-first switch is for them. */
    tracked: boolean;
    onchange: (next: GameLaunch) => void;
  } = $props();

  const cfg = $derived(gl.config);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  // ---- one write at a time
  // Every change sends the whole config, built from the last one the service
  // answered with. Two at once were built from the same copy and the second
  // undid the first, so the old guard dropped the second press instead and the
  // switch went back (Dec 2026). They queue here, each built when its turn
  // comes. The `set` forms throw after the toast, for a switch to go back;
  // `save` and `steam` are for buttons and fields, where the toast is all.
  let busy = $state(false);
  let queue: Promise<unknown> = Promise.resolve();
  function inTurn(fn: () => Promise<void>): Promise<void> {
    const run = queue.then(async () => {
      busy = true;
      try {
        await fn();
      } finally {
        busy = false;
      }
    });
    queue = run.catch(() => {});
    return run;
  }
  const setConfig = (build: (c: LaunchConfig) => Partial<LaunchConfig>) =>
    inTurn(async () => {
      try {
        onchange(await api.setGameLaunch(gl.slug, { ...gl.config, ...build(gl.config) }));
      } catch (e) {
        toastError(errText(e));
        throw e;
      }
    });
  const save = (patch: Partial<LaunchConfig>) => setConfig(() => patch).catch(() => {});
  const flag = (patch: Partial<ProtonFlags>) => setConfig((c) => ({ proton: { ...c.proton, ...patch } }));

  // ---- Steam's side

  let writes = 0;
  const setSteam = (change: api.SteamChange, closeSteam = false) =>
    inTurn(async () => {
      writes++;
      try {
        onchange(await api.steamLaunchSetup(gl.slug, change, closeSteam));
      } catch (e) {
        const text = errText(e);
        // Only from a service too old to keep the change.
        toastError(text.includes("steam_running") ? $_("console.steam_open") : text);
        throw e;
      }
    });
  const steam = (change: api.SteamChange, closeSteam = false) => setSteam(change, closeSteam).catch(() => {});

  /** Asked for with Steam open: shown as set, since the service will do it. */
  const waiting = $derived(gl.steam?.waiting ?? null);
  const runnerOn = $derived(waiting?.runner ?? gl.steam?.wrapped ?? false);
  const protonNow = $derived(waiting?.proton ?? gl.steam?.compat_tool ?? "");

  // The service makes it on its own once Steam closes: look while the window is
  // the one in use, and as soon as it is again.
  const anyWaiting = $derived(waiting != null);
  $effect(() => {
    if (!anyWaiting) return;
    const slug = gl.slug;
    let alive = true;
    const look = async () => {
      if (busy || !document.hasFocus()) return;
      const before = writes;
      const next = await api.gameLaunch(slug).catch(() => null);
      if (!next || !alive || busy || writes !== before) return;
      if (JSON.stringify(next.steam) !== JSON.stringify(gl.steam)) onchange(next);
    };
    const timer = setInterval(look, 4000);
    window.addEventListener("focus", look);
    return () => {
      alive = false;
      clearInterval(timer);
      window.removeEventListener("focus", look);
    };
  });

  /** The games closing Steam would close, while it is asked. */
  let closing = $state<string[] | null>(null);
  function closeSteamNow() {
    closing = null;
    const { runner, proton } = waiting ?? {};
    void steam({ runner: runner ?? undefined, proton: proton ?? undefined }, true);
  }
  async function askCloseSteam() {
    // Looked at again now: a game may have been opened since.
    const now = await api.gameLaunch(gl.slug).catch(() => gl);
    const open = now.steam?.open_games ?? [];
    if (open.length > 0) closing = open;
    else closeSteamNow();
  }

  /** The Flatpak on its own: Steam cannot open the Hoard inside it. */
  const cannotWrap = $derived(gl.steam?.can_wrap === false && !gl.steam.wrapped);

  /** Something set here only reaches a Steam game with Hoard in front of it. */
  const needsRunner = $derived.by(() => {
    if (!gl.steam || (runnerOn && waiting?.runner == null) || cannotWrap) return false;
    const c = cfg;
    return (
      c.gamemode ||
      c.mangohud ||
      c.fpsLimit != null ||
      c.gamescope ||
      Object.values(c.proton).some(Boolean) ||
      Object.keys(c.env).length > 0 ||
      c.args !== "" ||
      c.before != null ||
      c.after != null
    );
  });

  // ---- what opens it

  const LAUNCHER: Record<string, string> = {
    epic: "Epic Games",
    galaxy: "GOG Galaxy",
    heroic: "Heroic",
    lutris: "Lutris",
    faugus: "Faugus",
    bottles: "Bottles",
    unifideck: "Unifideck",
    ea: "EA App",
    ubisoft: "Ubisoft Connect",
    battlenet: "Battle.net",
    itch: "itch.io",
    xbox: "Xbox",
  };
  const SHOP: Record<string, string> = {
    epic: "Epic Games",
    gog: "GOG",
    amazon: "Amazon Games",
    ea: "EA App",
    ubisoft: "Ubisoft Connect",
    battlenet: "Battle.net",
    itch: "itch.io",
  };
  const launcher = $derived.by(() => {
    const s = gl.store;
    if (!s) return "";
    const via = LAUNCHER[s.via] ?? s.via;
    const shop = SHOP[s.store];
    return shop && shop !== via && !via.startsWith("GOG") ? `${via} (${shop})` : via;
  });
  /** Its launcher starts it from a link: Hoard's options do not reach it. */
  const byLauncher = $derived(gl.opener.kind === "store" && gl.opener.uri != null);

  const opensWith = $derived.by(() => {
    const o = gl.opener;
    switch (o.kind) {
      case "steam":
        return o.installed ? $_("console.launch_via_steam") : $_("console.launch_via_steam_missing");
      case "shortcut":
        return $_("console.launch_via_shortcut", { values: { name: o.name } });
      case "store":
        return $_("console.launch_via_store", { values: { launcher } });
      case "program":
        if (o.guessed) {
          return $_(o.source ? `console.launch_via_guessed_${o.source}` : "console.launch_via_guessed");
        }
        return o.wine ? $_("console.launch_via_wine") : $_("console.launch_via_program");
      default:
        return $_("console.launch_via_nothing");
    }
  });
  const opensDetail = $derived.by(() => {
    const o = gl.opener;
    if (o.kind === "program") return o.program;
    if (o.kind === "shortcut") return o.exe;
    if (o.kind === "store") return o.exe ?? gl.store?.install_dir ?? null;
    return null;
  });

  // ---- the programs in its folder

  const showPrograms = $derived(
    gl.candidates.length > 0 && gl.opener.kind !== "steam" && gl.opener.kind !== "shortcut",
  );
  /** Automatic has something to open it with. An older service does not say. */
  const automaticOpens = $derived.by(() => {
    const a = gl.automatic;
    return !a || (a.kind === "steam" ? a.installed : a.kind !== "nothing");
  });
  // Clearing the pick with nothing to take its place left GTA VI with a grey Play
  // button and no way back to its program (Dec 2026).
  function goAutomatic() {
    if (cfg.program && !automaticOpens) {
      toastInfo($_("console.launch_auto_nothing", { values: { program: baseName(cfg.program) } }));
      return;
    }
    void save({ program: null });
  }
  const programOptions = $derived.by(() => {
    const found = gl.candidates.map((c) => c.path);
    const paths = cfg.program && !automaticOpens ? found : ["", ...found];
    return cfg.program && !paths.includes(cfg.program) ? [...paths, cfg.program] : paths;
  });
  const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;
  function programLabel(path: string): string {
    if (path === "") return gl.store ? $_("console.launch_by_launcher", { values: { launcher } }) : $_("console.launch_auto");
    const c = gl.candidates.find((c) => c.path === path);
    return c?.native && gl.os !== "windows" ? `${baseName(path)} · Linux` : baseName(path);
  }

  // ---- what stops it (`hoard launch diagnose`, offline)

  /** Shown here; the rest is for the CLI and agents. `options_not_applied`
   *  has its own note, `no_program` and `not_installed` say so above. */
  const SHOWN = new Set([
    "runner_missing",
    "runner_elsewhere",
    "runner_other_game",
    "proton_missing",
    "program_missing",
    "tool_missing",
    "side_program_missing",
    "no_wine",
    "umu_downloads_proton",
    "did_not_start",
    "crashed_at_start",
    "missing_dll",
    "no_vulkan",
    "anticheat_failed",
    "prefix_broken",
  ]);
  let findings = $state<LaunchFinding[]>([]);
  let lastLog = $state<string | null>(null);
  $effect(() => {
    if (section !== "launch") return;
    const slug = gl.slug;
    // Again after every change: a fix makes its finding go.
    void gl.config;
    void gl.steam?.launch_options;
    void gl.steam?.compat_tool;
    void gl.steam?.waiting;
    let alive = true;
    api
      .launchDiagnose(slug, false)
      .then((d) => {
        if (!alive) return;
        findings = d.findings.filter((f) => f.level !== "info" && SHOWN.has(f.code));
        lastLog = d.log ?? null;
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  /** What the Fix button does, when there is one. */
  function fixFor(f: LaunchFinding): (() => void) | null {
    switch (f.code) {
      case "runner_missing":
      case "runner_elsewhere":
      case "runner_other_game":
        return () => steam({ runner: true });
      case "proton_missing":
        return () => steam({ proton: "" });
      case "program_missing":
        return () => save({ program: null });
      case "no_wine":
      case "umu_downloads_proton":
        return () => openSettings("proton");
      case "tool_missing": {
        const off: Record<string, Partial<LaunchConfig>> = {
          gamemode: { gamemode: false },
          mangohud: { mangohud: false },
          gamescope: { gamescope: false },
        };
        const patch = off[f.params?.tool ?? ""];
        return patch ? () => save(patch) : null;
      }
      case "side_program_missing": {
        const which = f.params?.which;
        if (which === "before") return () => save({ before: null });
        if (which === "after") return () => save({ after: null });
        return null;
      }
      default:
        return null;
    }
  }
  const logFolder = (log: string) => log.slice(0, Math.max(log.lastIndexOf("/"), log.lastIndexOf("\\")));

  // ---- what other players found (Compatibility)

  let compat = $state<Compat | null>(null);
  $effect(() => {
    if (section !== "compat" || gl.os !== "linux") return;
    const slug = gl.slug;
    let alive = true;
    compat = null;
    api
      .gameCompat(slug)
      .then((c) => alive && (compat = c))
      .catch(() => {});
    return () => {
      alive = false;
    };
  });
  const TIERS = ["platinum", "gold", "silver", "bronze", "borked", "pending"];
  const tierLabel = (t: string) => (TIERS.includes(t) ? $_(`console.tier_${t}`) : t);

  // Windows tells a program by its extension; anywhere else a filter would hide
  // most of them.
  const PROGRAM_EXT = ["exe", "bat", "cmd"];
  async function pickFile(title: string, from?: string | null): Promise<string | null> {
    try {
      const f = await openDialog({
        multiple: false,
        directory: false,
        title,
        defaultPath: from ?? undefined,
        filters: isWindows()
          ? [{ name: $_("console.launch_program"), extensions: PROGRAM_EXT }]
          : undefined,
      });
      return typeof f === "string" ? f : null;
    } catch {
      return null;
    }
  }

  let folderCandidates = $state<api.Candidate[] | null>(null);
  let pickingFolder = $state(false);
  async function pickGameFolder() {
    if (pickingFolder || busy) return;
    let dir: string | null = null;
    try {
      const d = await openDialog({
        multiple: false,
        directory: true,
        title: $_("console.launch_pick_folder_title"),
      });
      dir = typeof d === "string" ? d : null;
    } catch {
      return;
    }
    if (!dir) return;
    pickingFolder = true;
    try {
      const found = await api.pickLaunchFolder(gl.slug, dir);
      if (found.length === 0) {
        toastInfo($_("console.launch_folder_empty"));
      } else if (found.length === 1) {
        await save({ program: found[0].path });
      } else {
        folderCandidates = found;
      }
    } catch (e) {
      toastError(errText(e));
    } finally {
      pickingFolder = false;
    }
  }

  let runningProcs = $state<api.RunningProcess[] | null>(null);
  let loadingProcs = $state(false);
  async function pickRunningGame() {
    if (loadingProcs || busy) return;
    loadingProcs = true;
    try {
      const list = (await api.listRunningProcesses()).filter((p) => !!p.exe);
      if (list.length === 0) {
        toastInfo($_("console.launch_link_running_empty"));
      } else {
        runningProcs = list;
      }
    } catch (e) {
      toastError(errText(e));
    } finally {
      loadingProcs = false;
    }
  }

  let argsDraft = $state("");
  $effect(() => {
    argsDraft = gl.config.args;
  });
  const saveArgs = () => {
    if (argsDraft.trim() !== cfg.args) void save({ args: argsDraft.trim() });
  };

  // ---- variables

  let envDraft = $state("");
  $effect(() => {
    envDraft = Object.entries(gl.config.env)
      .map(([k, v]) => `${k}=${v}`)
      .join("\n");
  });
  /** `NAME=value` per line. A line copied from ProtonDB works too
   *  (`A=1 gamemoderun %command% -dx11`): its wrappers turn on their switches
   *  and what follows `%command%` goes to the arguments. */
  function parseEnv(text: string) {
    const env: Record<string, string> = {};
    const tail: string[] = [];
    const tools = { gamemode: false, mangohud: false };
    for (const line of text.split("\n")) {
      const at = line.indexOf("%command%");
      for (const tok of (at >= 0 ? line.slice(0, at) : line).trim().split(/\s+/)) {
        const eq = tok.indexOf("=");
        if (eq > 0 && !tok.startsWith("-")) env[tok.slice(0, eq)] = tok.slice(eq + 1);
        else if (tok === "gamemoderun") tools.gamemode = true;
        else if (tok === "mangohud") tools.mangohud = true;
      }
      if (at >= 0 && line.slice(at + 9).trim()) tail.push(line.slice(at + 9).trim());
    }
    return { env, tail: tail.join(" "), tools };
  }
  function saveEnv() {
    const { env, tail, tools } = parseEnv(envDraft);
    const patch: Partial<LaunchConfig> = {};
    if (JSON.stringify(env) !== JSON.stringify(cfg.env)) patch.env = env;
    if (tail && !cfg.args.includes(tail)) patch.args = cfg.args ? `${cfg.args} ${tail}` : tail;
    if (tools.gamemode && !cfg.gamemode) patch.gamemode = true;
    if (tools.mangohud && !cfg.mangohud) patch.mangohud = true;
    if (Object.keys(patch).length) void save(patch);
    else envDraft = Object.entries(cfg.env).map(([k, v]) => `${k}=${v}`).join("\n");
  }

  // ---- size, measured once per game when Actions opens

  let size = $state<number | null | undefined>(undefined);
  $effect(() => {
    if (section !== "actions" || !gl.install_dir) return;
    const slug = gl.slug;
    let alive = true;
    size = undefined;
    api
      .installSize(slug)
      .then((b) => alive && (size = b))
      .catch(() => alive && (size = null));
    return () => {
      alive = false;
    };
  });

  // ---- performance

  const FPS = ["off", "30", "40", "45", "60", "72", "90", "120", "144", "165", "240"];
  const RES = ["native", "1280x720", "1280x800", "1600x900", "1920x1080", "2560x1440", "3840x2160"];
  const res = $derived(
    cfg.gamescopeWidth && cfg.gamescopeHeight ? `${cfg.gamescopeWidth}x${cfg.gamescopeHeight}` : "native",
  );
  function pickRes(v: string) {
    const [w, h] = v === "native" ? [null, null] : v.split("x").map(Number);
    void save({ gamescopeWidth: w, gamescopeHeight: h });
  }

  const protonOptions = $derived.by(() => {
    const names = ["", ...(gl.steam?.compat_tools ?? []).map((t) => t.name)];
    const now = protonNow;
    return now && !names.includes(now) ? [...names, now] : names;
  });
  const protonLabel = (name: string) =>
    name === ""
      ? $_("console.proton_default")
      : (gl.steam?.compat_tools.find((t) => t.name === name)?.label ?? name);

  /** Switches already moved, waiting for the service to save them. */
  const intent = new Intent();

  const openFolder = (path: string) => api.openFolder(path).catch((e) => toastError(errText(e)));
  // ---- what each switch's tooltip adds to its row (`tooltip.ts`), by title
  const swTips = $derived<Record<string, string>>({
    [$_("console.cloud_first")]: $_("tip.cloud_first"),
    [$_("console.runner_title")]: $_("tip.runner"),
    [$_("console.proton_wayland")]: $_("tip.proton_wayland"),
    [$_("console.proton_wined3d")]: $_("tip.proton_wined3d"),
    [$_("console.proton_nvapi")]: $_("tip.proton_nvapi"),
    [$_("console.proton_log")]: $_("tip.proton_log"),
    MangoHud: $_("tip.mangohud"),
    Gamescope: $_("tip.gamescope"),
  });
</script>

<!-- Moves when pressed and stays (`../intent.svelte.ts`); `set` writes the
     value it is given. -->
{#snippet sw(
  title: string,
  desc: string | null,
  on: boolean,
  set: (v: boolean) => Promise<unknown>,
  off = false,
  waits = false,
)}
  <div class="cx-row" data-tip={swTips[title]}>
    <div>
      <div class="rt">{title}</div>
      {#if desc}<div class="rd">{desc}</div>{/if}
      {#if waits}<div class="rd cx-waits" role="status">{$_("console.steam_waiting")}</div>{/if}
    </div>
    <div class="rc">
      {#if waits}{@render closeSteam()}{/if}
      <button
        type="button"
        class="cx-sw"
        role="switch"
        aria-checked={intent.shown(title, on)}
        aria-label={title}
        disabled={off}
        use:intent.follow={[title, on]}
        onclick={() => intent.press(title, on, set)}
      ></button>
    </div>
  </div>
{/snippet}

{#snippet closeSteam()}
  <button type="button" class="cx-btn muted" disabled={busy} onclick={askCloseSteam}
    >{$_("console.steam_close_now")}</button
  >
{/snippet}

{#snippet program(title: string, desc: string, value: string | null, set: (v: string | null) => void)}
  <div class="cx-row">
    <div>
      <div class="rt">{title}</div>
      <div class="rd">{desc}</div>
      {#if value}<div class="rd mono"><PathLink path={value} /></div>{/if}
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn muted"
        disabled={busy}
        onclick={async () => {
          const f = await pickFile(title, value);
          if (f) set(f);
        }}>{$_("console.pick")}</button
      >
      {#if value}
        <button type="button" class="cx-btn muted" disabled={busy} onclick={() => set(null)}
          >{$_("console.remove")}</button
        >
      {/if}
    </div>
  </div>
{/snippet}

{#snippet notes()}
  {#if needsRunner && section !== "launch" && !byLauncher}
    <div class="cx-row cx-note">
      <div>
        <div class="rt">{$_("console.needs_runner")}</div>
        {#if waiting?.runner}<div class="rd cx-waits" role="status">{$_("console.steam_waiting")}</div>{/if}
      </div>
      <div class="rc">
        {#if waiting?.runner}
          {@render closeSteam()}
        {:else}
          <button type="button" class="cx-btn" disabled={busy} onclick={() => steam({ runner: true })}
            >{$_("console.runner_on")}</button
          >
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

{@render notes()}

{#if section === "launch"}
  {#each findings as f (f.code + (f.params?.tool ?? "") + (f.params?.which ?? ""))}
    {@const fix = fixFor(f)}
    <div class="cx-row cx-note">
      <div>
        <div class="rt">{$_(`console.diag_${f.code}`, { values: f.params ?? {} })}</div>
      </div>
      <div class="rc">
        {#if fix}
          <button type="button" class="cx-btn" disabled={busy} onclick={fix}>{$_("console.diag_fix")}</button>
        {:else if lastLog && (f.code === "crashed_at_start" || f.code === "did_not_start")}
          <button type="button" class="cx-btn muted" onclick={() => openFolder(logFolder(lastLog!))}
            ><FolderOpen size="1.05em" />{$_("console.diag_log")}</button
          >
        {/if}
      </div>
    </div>
  {/each}
{/if}

{#if section === "actions"}
  {#if tracked}
    {@render sw($_("console.cloud_first"), $_("console.cloud_first_desc"), cfg.cloudFirst, (v) =>
      setConfig(() => ({ cloudFirst: v })),
    )}
  {/if}
  {#if gl.opener.kind !== "nothing" && !byLauncher}
    {@render program($_("console.before"), $_("console.before_desc"), cfg.before, (v) => save({ before: v }))}
    {@render program($_("console.after"), $_("console.after_desc"), cfg.after, (v) => save({ after: v }))}
  {/if}
  {#if gl.install_dir}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("console.install_folder")}</div>
        <div class="rd">
          {size === undefined
            ? $_("console.install_measuring")
            : size == null
              ? "—"
              : $_("console.install_size", { values: { size: formatBytes(size) } })}
        </div>
        <div class="rd mono"><PathLink path={gl.install_dir} /></div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn muted" onclick={() => openFolder(gl.install_dir!)}
          ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
        >
      </div>
    </div>
  {/if}
{:else if section === "launch"}
  <div class="cx-row">
    <div>
      <div class="rt">{$_("console.launch_opens")}</div>
      <div class="rd">{opensWith}</div>
      {#if opensDetail}<div class="rd mono"><PathLink path={opensDetail} /></div>{/if}
      {#if gl.opener.kind === "nothing"}
        <div class="rd">{$_("console.launch_auto_learn_hint")}</div>
      {/if}
    </div>
    <div class="rc">
      {#if gl.opener.kind === "program" && gl.opener.guessed}
        {@const guessedPath = gl.opener.program}
        <button
          type="button"
          class="cx-btn"
          disabled={busy}
          onclick={() => void save({ program: guessedPath })}
          >{$_("console.launch_confirm_btn")}</button
        >
      {/if}
      <button
        type="button"
        class={gl.opener.kind === "nothing" ? "cx-btn" : "cx-btn muted"}
        disabled={busy}
        data-tip={isWindows() ? undefined : $_("tip.launch_pick")}
        onclick={async () => {
          const f = await pickFile($_("console.launch_pick"), cfg.program ?? gl.install_dir);
          if (f) void save({ program: f });
        }}>{$_("console.launch_pick")}</button
      >
      <button
        type="button"
        class="cx-btn muted"
        disabled={busy || pickingFolder}
        onclick={pickGameFolder}>{$_("console.launch_pick_folder")}</button
      >
      {#if gl.opener.kind === "nothing"}
        <button
          type="button"
          class="cx-btn muted"
          disabled={busy || loadingProcs}
          onclick={pickRunningGame}>{$_("console.launch_link_running")}</button
        >
      {/if}
      {#if cfg.program}
        <button type="button" class="cx-btn muted" disabled={busy} onclick={goAutomatic}
          >{$_("console.launch_auto")}</button
        >
      {/if}
    </div>
  </div>
  {#if showPrograms}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("console.launch_program")}</div>
        <div class="rd">{$_("console.launch_program_desc")}</div>
      </div>
      <div class="rc">
        <Stepper
          value={cfg.program ?? ""}
          options={programOptions}
          label={programLabel}
          onchange={(v) => save({ program: v === "" ? null : v })}
          disabled={busy}
        />
      </div>
    </div>
  {/if}
  {#if gl.opener.kind !== "nothing" && !byLauncher}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("console.launch_args")}</div>
        <div class="rd">{$_("console.launch_args_desc")}</div>
      </div>
      <div class="rc">
        <input
          class="cx-input mono"
          type="text"
          spellcheck="false"
          autocomplete="off"
          placeholder="-windowed"
          bind:value={argsDraft}
          onblur={saveArgs}
          onkeydown={(e) => e.key === "Enter" && saveArgs()}
        />
      </div>
    </div>
  {/if}
  {#if gl.steam}
    {@render sw(
      $_("console.runner_title"),
      cannotWrap ? $_("console.runner_flatpak") : $_("console.runner_desc"),
      runnerOn,
      (v) => setSteam({ runner: v }),
      cannotWrap,
      waiting?.runner != null,
    )}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("console.steam_line")}</div>
        <div class="rd mono">{gl.steam.launch_options || $_("console.steam_line_none")}</div>
      </div>
    </div>
  {/if}
{:else if section === "compat"}
  {#if compat?.protondb}
    {@const p = compat.protondb}
    <div class="cx-row">
      <div>
        <div class="rt">ProtonDB</div>
        <div class="rd">
          {$_("console.protondb_desc", { values: { tier: tierLabel(p.tier), reports: p.reports } })}
        </div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn muted" onclick={() => openExternal(p.url)}>{$_("console.open")}</button>
      </div>
    </div>
  {/if}
  {#if compat?.anticheat}
    {@const a = compat.anticheat}
    <div class="cx-row" class:cx-note={a.status === "broken" || a.status === "denied"}>
      <div>
        <div class="rt">{$_("console.anticheat")}</div>
        <div class="rd">
          {$_(`console.anticheat_${a.status}`, { values: { names: a.anticheats.join(", ") } })}
        </div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn muted" onclick={() => openExternal(a.url)}>{$_("console.open")}</button>
      </div>
    </div>
  {/if}
  {#each gl.prefixes as p (p.root)}
    <div class="cx-row">
      <div>
        <div class="rt">{$_(p.kind === "proton" ? "console.prefix_proton" : "console.prefix_wine")}</div>
        <div class="rd">{$_("console.prefix_desc")}</div>
        <div class="rd mono"><PathLink path={p.root} /></div>
      </div>
      <div class="rc">
        <button type="button" class="cx-btn muted" onclick={() => openFolder(p.root)}
          ><FolderOpen size="1.05em" />{$_("history.export_open_folder")}</button
        >
      </div>
    </div>
  {/each}
  {#if gl.steam && protonOptions.length > 1 && !byLauncher}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("console.proton_version")}</div>
        <div class="rd">{$_("console.proton_version_desc")}</div>
        {#if waiting?.proton != null}<div class="rd cx-waits" role="status">{$_("console.steam_waiting")}</div>{/if}
      </div>
      <div class="rc">
        {#if waiting?.proton != null}{@render closeSteam()}{/if}
        <Stepper
          value={protonNow}
          options={protonOptions}
          label={protonLabel}
          onchange={(v) => steam({ proton: v })}
          disabled={busy}
        />
      </div>
    </div>
  {/if}
  {#if !byLauncher}
  {@render sw($_("console.proton_wayland"), $_("console.proton_wayland_desc"), cfg.proton.wayland, (v) =>
    flag({ wayland: v }),
  )}
  {@render sw($_("console.proton_wined3d"), $_("console.proton_wined3d_desc"), cfg.proton.wined3d, (v) =>
    flag({ wined3d: v }),
  )}
  {@render sw($_("console.proton_nvapi"), $_("console.proton_nvapi_desc"), cfg.proton.nvapi, (v) =>
    flag({ nvapi: v }),
  )}
  {@render sw($_("console.proton_no_esync"), $_("console.proton_sync_desc"), cfg.proton.noEsync, (v) =>
    flag({ noEsync: v }),
  )}
  {@render sw($_("console.proton_no_fsync"), $_("console.proton_sync_desc"), cfg.proton.noFsync, (v) =>
    flag({ noFsync: v }),
  )}
  {@render sw($_("console.proton_log"), $_("console.proton_log_desc"), cfg.proton.log, (v) =>
    flag({ log: v }),
  )}
  <div class="cx-row stack">
    <div>
      <div class="rt">{$_("console.env")}</div>
      <div class="rd">{$_("console.env_desc")}</div>
    </div>
    <textarea
      class="cx-input mono cx-env"
      rows="3"
      spellcheck="false"
      placeholder="DXVK_HUD=fps"
      bind:value={envDraft}
      onblur={saveEnv}
    ></textarea>
  </div>
  {/if}
{:else if section === "perf"}
  {@render sw(
    "GameMode",
    gl.tools.gamemode ? $_("console.gamemode_desc") : $_("console.not_installed"),
    cfg.gamemode,
    (v) => setConfig(() => ({ gamemode: v })),
    !gl.tools.gamemode && !cfg.gamemode,
  )}
  {@render sw(
    "MangoHud",
    gl.tools.mangohud ? $_("console.mangohud_desc") : $_("console.not_installed"),
    cfg.mangohud,
    (v) => setConfig(() => ({ mangohud: v })),
    !gl.tools.mangohud && !cfg.mangohud,
  )}
  <div class="cx-row">
    <div>
      <div class="rt">{$_("console.fps_limit")}</div>
      <div class="rd">{$_("console.fps_limit_desc")}</div>
    </div>
    <div class="rc">
      <Stepper
        value={cfg.fpsLimit == null ? "off" : String(cfg.fpsLimit)}
        options={FPS}
        label={(v) => (v === "off" ? $_("console.fps_off") : v)}
        onchange={(v) => save({ fpsLimit: v === "off" ? null : Number(v) })}
        disabled={busy}
      />
    </div>
  </div>
  {@render sw(
    "Gamescope",
    gl.tools.gamescope ? $_("console.gamescope_desc") : $_("console.not_installed"),
    cfg.gamescope,
    (v) => setConfig(() => ({ gamescope: v })),
    !gl.tools.gamescope && !cfg.gamescope,
  )}
  {#if cfg.gamescope}
    <div class="cx-row">
      <div><div class="rt">{$_("console.gamescope_res")}</div></div>
      <div class="rc">
        <Stepper
          value={res}
          options={RES}
          label={(v) => (v === "native" ? $_("console.gamescope_native") : v.replace("x", " × "))}
          onchange={pickRes}
          disabled={busy}
        />
      </div>
    </div>
    {@render sw($_("console.gamescope_fullscreen"), null, cfg.gamescopeFullscreen, (v) =>
      setConfig(() => ({ gamescopeFullscreen: v })),
    )}
  {/if}
{/if}

<Dialog
  open={folderCandidates !== null}
  title={$_("console.launch_folder_pick_title")}
  wide
  onClose={() => (folderCandidates = null)}
>
  {#each folderCandidates ?? [] as c (c.path)}
    <div class="cx-row">
      <div>
        <div class="rt">{baseName(c.path)}</div>
        <div class="rd mono" style="word-break: break-all"><PathLink path={c.path} /></div>
      </div>
      <div class="rc">
        <button
          type="button"
          class="cx-btn muted"
          onclick={() => {
            const p = c.path;
            folderCandidates = null;
            void save({ program: p });
          }}>{$_("console.pick")}</button
        >
      </div>
    </div>
  {/each}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" onclick={() => (folderCandidates = null)}>
      {$_("common.cancel")}
    </button>
  {/snippet}
</Dialog>

<Dialog
  open={runningProcs !== null}
  title={$_("console.launch_link_running_title")}
  wide
  onClose={() => (runningProcs = null)}
>
  {#each runningProcs ?? [] as p (p.exe ?? p.name)}
    {#if p.exe}
      {@const exe = p.exe}
      <div class="cx-row">
        <div>
          <div class="rt">{p.name}</div>
          <div class="rd mono" style="word-break: break-all"><PathLink path={exe} /></div>
        </div>
        <div class="rc">
          <button
            type="button"
            class="cx-btn muted"
            onclick={() => {
              runningProcs = null;
              void save({ program: exe });
            }}>{$_("console.pick")}</button
          >
        </div>
      </div>
    {/if}
  {/each}
  {#snippet actions()}
    <button type="button" class="cx-btn muted" onclick={() => (runningProcs = null)}>
      {$_("common.cancel")}
    </button>
  {/snippet}
</Dialog>

<style>
  .cx-note {
    border-color: var(--acc-line);
  }
  .cx-env {
    width: 100%;
    min-height: calc(var(--u) * 76);
    border-radius: calc(var(--u) * 14);
    line-height: 1.5;
    resize: vertical;
  }
</style>

<Dialog open={closing !== null} title={$_("console.steam_close_title")} onClose={() => (closing = null)}>
  <p>{$_("console.steam_close_body", { values: { games: (closing ?? []).join(", ") } })}</p>
  {#snippet actions()}
    <button type="button" class="cx-btn danger solid" data-nav-danger onclick={closeSteamNow}>{$_("console.steam_close_now")}</button>
    <button type="button" class="cx-btn muted" onclick={() => (closing = null)}>{$_("common.cancel")}</button>
  {/snippet}
</Dialog>
