<script lang="ts">
  /**
   * A game's versions, and everything done with them: how the folder is backed
   * up in four boxes, the versions pinned at the top, then the rest down a line
   * of time, day by day, with a filled dot on the one this device holds. The
   * last ten first and the older ones on demand. A game with several folders
   * picks which one on top, and everything below is that folder's.
   *
   * Picking several turns each row into one checkbox, the dots of the line
   * into its boxes, for deleting them in one go.
   */
  import { Download, Files, ListChecks, RotateCcw, ShieldCheck, Trash2 } from "@lucide/svelte";
  import { _ } from "svelte-i18n";

  import { offerUndo } from "../../lib/actions/navUndo";
  import * as api from "../../lib/api";
  import type { PlaytimeSummary, SnapshotDetail, SnapshotEntry, TrackedSave, VersionMarks as Marks } from "../../lib/api";
  import Button from "../../lib/components/Button.svelte";
  import LearnedFiles from "../../lib/components/LearnedFiles.svelte";
  import Modal from "../../lib/components/Modal.svelte";
  import { isCloudLoggedIn } from "../../lib/stores/cloud";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { dayKey, fmtDateTime, fmtDay, fmtTime, formatBytes, signedBytes } from "../../lib/utils/format";
  import { glide } from "../glide";
  import ExportDialog from "../history/ExportDialog.svelte";
  import { topOf, withMarks } from "../history/marks";
  import VersionMarks from "../history/VersionMarks.svelte";
  import VersionName from "../history/VersionName.svelte";
  import { keep, lastSeen } from "../lastSeen";
  import FolderBoxes from "./FolderBoxes.svelte";
  import { gameDays } from "./gameStats";
  import VersionMenu from "./VersionMenu.svelte";

  let {
    saves,
    titleOf,
    countOf,
    playtime,
    now,
    onRestore,
    onChanged,
  }: {
    saves: TrackedSave[];
    titleOf: (s: TrackedSave) => string;
    countOf: (s: TrackedSave) => number;
    playtime: PlaytimeSummary | null;
    now: number;
    onRestore: (save: TrackedSave, version: SnapshotEntry) => void;
    onChanged: () => unknown;
  } = $props();

  let picked = $state<string | null>(null);
  const save = $derived(saves.find((s) => s.save_id === picked) ?? saves[0] ?? null);
  // Plain values: `saves` is a new list every few seconds, and an effect
  // reading it would ask the server again each time.
  const id = $derived(save?.save_id ?? null);
  const count = $derived(save ? countOf(save) : 0);
  const errText = (e: unknown) => (typeof e === "string" ? e : (e as Error).message);

  // Kept per folder across visits: the tab opens on what it showed last time
  // and fills in what is new, instead of blanking while it asks. A backup that
  // lands (`count` moves) brings the new one in.
  let list = $state<SnapshotEntry[] | null>(null);
  let listOf: string | null = null;
  let again = $state(0);
  // Self-hosted only: Hoard One has no trash, what is deleted there is gone.
  let trash = $state(false);
  $effect(() => {
    const of = id;
    const deleted = trash && !$isCloudLoggedIn;
    void count;
    void again;
    if (!of) return;
    if (listOf !== of) {
      listOf = of;
      list = lastSeen<SnapshotEntry[]>(`versions:${of}`);
      older = false;
      opened = {};
      stopPicking();
    }
    let alive = true;
    api
      .listSaveSnapshots(of, deleted)
      .then((all) => alive && show(of, all.sort((a, b) => b.version_num - a.version_num)))
      .catch(() => {
        if (alive && list === null) list = [];
      });
    return () => {
      alive = false;
    };
  });
  function show(of: string, next: SnapshotEntry[]) {
    list = next;
    keep(`versions:${of}`, next.filter((v) => !v.deleted_at));
  }

  let canMark = $state(false);
  $effect(() => {
    api
      .hasVersionMarks()
      .then((yes) => (canMark = yes))
      .catch(() => {});
  });

  const top = $derived(topOf(list ?? []));
  const rest = $derived((list ?? []).filter((v) => v.pin_order == null || v.deleted_at));
  const FIRST = 10;
  let older = $state(false);
  const here = $derived(save?.local_version_num ?? null);

  const days = $derived.by(() => {
    const played = save ? gameDays(playtime, save.game_slug) : {};
    const out: { key: string; label: string; secs: number; list: SnapshotEntry[] }[] = [];
    for (const v of older ? rest : rest.slice(0, FIRST)) {
      const key = dayKey(v.created_at);
      if (out.at(-1)?.key !== key)
        out.push({ key, label: $fmtDay(v.created_at, now), secs: played[key] ?? 0, list: [] });
      out.at(-1)!.list.push(v);
    }
    return out;
  });

  function duration(secs: number): string {
    const h = Math.floor(secs / 3600);
    const m = Math.round((secs % 3600) / 60);
    return h > 0
      ? $_("history.dur_hm", { values: { h, m } })
      : $_("history.dur_m", { values: { m: Math.max(m, 1) } });
  }

  /** What a version changed against the one before it. The server does not
   *  know it for the oldest ones: those say what they hold. */
  type Fact = { text: string; tip?: string };
  function changes(v: SnapshotEntry, pinned: boolean): Fact[] {
    const { c, r, d } = v.insight ?? {};
    if (!c && !r && !d)
      return [
        { text: $_("history.files_count", { values: { count: v.file_count } }) },
        { text: formatBytes(v.total_size_bytes) },
      ];
    const before = (list ?? []).find((o) => o.version_num < v.version_num)?.version_num;
    const tip = before
      ? $_("history.delta_vs", { values: { version: before } })
      : $_("history.delta_vs_previous");
    const out: Fact[] = [];
    if (c) out.push({ text: $_("history.changed_files", { values: { count: c } }), tip });
    if (r) out.push({ text: $_("history.removed_files", { values: { count: r } }), tip });
    if (d && !(pinned && c)) out.push({ text: signedBytes(d), tip });
    return out;
  }
  /** A pinned one says less: its place takes the room of the last fact. */
  function facts(v: SnapshotEntry, pinned: boolean): Fact[] {
    const own = `v${v.version_num}`;
    return [
      ...((v.name ?? v.insight?.t ?? own) === own ? [] : [{ text: own }]),
      {
        text: pinned ? $fmtDay(v.created_at, now, true) : $fmtTime(v.created_at),
        tip: $fmtDateTime(v.created_at),
      },
      ...(v.device_name ? [{ text: v.device_name }] : []),
      ...changes(v, pinned),
      ...(v.insight?.t && (v.insight.n ?? 0) > 1
        ? [{ text: $_("history.more_saves", { values: { count: v.insight.n! - 1 } }) }]
        : []),
    ];
  }

  async function mark(v: SnapshotEntry, marks: Marks) {
    if (!id || !list) return;
    const of = id;
    const before = list;
    show(of, withMarks(before, v.version_num, marks));
    try {
      await api.setVersionMarks(of, v.version_num, marks);
    } catch (e) {
      if (id === of) show(of, before);
      toastError(errText(e));
    }
  }

  // ---- the files of a version

  let opened = $state<Record<number, boolean>>({});
  let details = $state<Record<string, SnapshotDetail>>({});

  async function toggleFiles(v: SnapshotEntry) {
    if (!id) return;
    const of = id;
    const n = v.version_num;
    opened[n] = !opened[n];
    if (!opened[n] || details[`${of}:${n}`]) return;
    try {
      details[`${of}:${n}`] = await api.saveSnapshotDetail(of, n);
    } catch (e) {
      if (id === of) opened[n] = false;
      toastError(errText(e));
    }
  }

  // ---- picking several, and deleting

  let picking = $state(false);
  let chosen = $state<number[]>([]);
  let asking = $state<SnapshotEntry[] | null>(null);
  let deleting = $state(false);

  function startPicking(v?: SnapshotEntry) {
    picking = true;
    chosen = v ? [v.version_num] : [];
    opened = {};
  }
  function stopPicking() {
    picking = false;
    chosen = [];
  }
  function choose(n: number) {
    chosen = chosen.includes(n) ? chosen.filter((c) => c !== n) : [...chosen, n];
  }
  // "All" leaves the secured ones out: deleting one of those is picking it. It
  // brings the older ones on screen, so nothing is picked unseen.
  const all = $derived((list ?? []).filter((v) => !v.deleted_at && !v.is_pinned).map((v) => v.version_num));
  const allChosen = $derived(all.length > 0 && all.every((n) => chosen.includes(n)));
  function chooseAll() {
    older = true;
    chosen = allChosen ? [] : [...all];
  }
  const securedAsked = $derived((asking ?? []).filter((v) => v.is_pinned).length);

  async function remove() {
    if (!id || !asking) return;
    const of = id;
    // Oldest first, so one that fails half way leaves the newest ones whole.
    const versions = asking.map((v) => v.version_num).sort((a, b) => a - b);
    deleting = true;
    let failed = 0;
    let why: unknown;
    for (const n of versions) {
      try {
        await api.deleteSnapshot(of, n);
      } catch (e) {
        failed += 1;
        why = e;
        console.warn(`deleting v${n} failed:`, e);
      }
    }
    if (failed && versions.length === 1) toastError(errText(why));
    else if (failed)
      toastError($_("history.bulk_delete_partial", { values: { done: versions.length - failed, failed } }));
    else toastSuccess($_("history.bulk_deleted_toast", { values: { count: versions.length } }));
    deleting = false;
    asking = null;
    stopPicking();
    again += 1;
    void onChanged();
  }

  async function recover(v: SnapshotEntry) {
    if (!id) return;
    try {
      await api.undeleteSnapshot(id, v.version_num);
      toastSuccess($_("history.recovered_toast", { values: { version: v.version_num } }));
      again += 1;
      void onChanged();
    } catch (e) {
      toastError(errText(e));
    }
  }

  let exporter = $state<ExportDialog>();

  const menuOf = (v: SnapshotEntry) => [
    {
      icon: Files,
      text: $_(opened[v.version_num] ? "console.version_files_hide" : "console.version_files"),
      run: () => void toggleFiles(v),
    },
    { icon: Download, text: $_("history.export"), tip: $_("tip.export"), run: () => void exporter?.show(v.version_num) },
    { icon: ListChecks, text: $_("console.versions_pick"), run: () => startPicking(v) },
    {
      icon: Trash2,
      text: $_("console.version_delete"),
      tip: $_($isCloudLoggedIn ? "tip.delete_version_cloud" : "tip.delete_version"),
      danger: true,
      run: () => (asking = [v]),
    },
  ];

  /** Escape leaves the picking first, and only then the game. Heard on the way
   *  down: the Collection listens on its own element, which hears it before
   *  Svelte's delegated handlers do. */
  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || !picking || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    const [were, of] = [chosen, id];
    stopPicking();
    offerUndo(() => {
      if (id !== of) return;
      picking = true;
      chosen = were;
    });
  }
</script>

{#snippet label(v: SnapshotEntry)}
  {#if v.version_num === here}<span class="cx-tag here" data-tip={$_("tip.version_here")}>{$_("console.version_here")}</span
    >{/if}
  {#if v.keeper && !v.is_pinned}<span class="cx-tag here" data-tip={$_("history.keeper_hint")}>{$_("history.keeper")}</span
    >{/if}
{/snippet}

{#snippet row(v: SnapshotEntry, place: number)}
  {@const fallback = v.insight?.t ?? `v${v.version_num}`}
  {@const detail = details[`${id}:${v.version_num}`]}
  <div class="cx-row cx-version" class:gone={!!v.deleted_at}>
    <div>
      <div class="rt">
        <VersionName
          name={v.name}
          {fallback}
          editable={canMark && !v.deleted_at}
          onRename={(name) => mark(v, { name })}
        />
        {@render label(v)}
        {#if v.is_pinned && !canMark}<ShieldCheck size="0.9em" />{/if}
      </div>
      <div class="rd cx-facts">
        {#each facts(v, place > 0) as f (f.text)}<span data-tip={f.tip}>{f.text}</span>{/each}
      </div>
    </div>
    <div class="rc">
      {#if v.deleted_at}
        <button type="button" class="cx-btn muted" data-tip={$_("tip.recover")} onclick={() => void recover(v)}
          ><RotateCcw size="1.05em" />{$_("history.recover")}</button
        >
      {:else}
        {#if canMark}
          <VersionMarks {place} count={top.length} secured={v.is_pinned} onMark={(m) => mark(v, m)} />
        {/if}
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.restore_version")}
          onclick={() => save && onRestore(save, v)}><RotateCcw size="1.05em" />{$_("history.restore")}</button
        >
        <VersionMenu items={menuOf(v)} />
      {/if}
    </div>
    {#if opened[v.version_num]}
      <div class="cx-vfiles">
        {#if detail}
          {#each detail.files as f (f.relative_path)}
            <div class="f"><span>{f.relative_path}</span><span>{formatBytes(f.size_bytes)}</span></div>
          {:else}
            <div class="none">{$_($isCloudLoggedIn ? "history.cloud_no_file_index" : "history.no_files")}</div>
          {/each}
        {:else}
          <div class="none">{$_("history.loading_files")}</div>
        {/if}
      </div>
    {/if}
  </div>
{/snippet}

<!-- The same row while picking: one checkbox, nothing else to press. -->
{#snippet pickRow(v: SnapshotEntry, pinned: boolean)}
  <button
    type="button"
    class="cx-row cx-version cx-vpick"
    class:gone={!!v.deleted_at}
    role="checkbox"
    aria-checked={chosen.includes(v.version_num)}
    disabled={!!v.deleted_at}
    onclick={() => choose(v.version_num)}
  >
    <span class="cx-check" aria-hidden="true"></span>
    <div>
      <div class="rt">
        <span>{v.name ?? v.insight?.t ?? `v${v.version_num}`}</span>
        {@render label(v)}
        {#if v.is_pinned}<ShieldCheck size="0.9em" />{/if}
      </div>
      <div class="rd cx-facts">
        {#each facts(v, pinned) as f (f.text)}<span>{f.text}</span>{/each}
      </div>
    </div>
  </button>
{/snippet}

<!-- What is done to several versions at once, on the line of the list's first
     title: it is about the list, not about the folder above it. -->
{#snippet severalTools()}
  {#if picking}
    <span class="n">{$_("console.versions_picked", { values: { n: chosen.length } })}</span>
    <button type="button" class="cx-btn muted" aria-pressed={allChosen} onclick={chooseAll}
      >{$_("console.versions_all")}</button
    >
    <button
      type="button"
      class="cx-btn danger"
      data-nav-danger
      disabled={chosen.length === 0}
      onclick={() => (asking = (list ?? []).filter((v) => chosen.includes(v.version_num)))}
      ><Trash2 size="1.05em" />{$_("console.version_delete")}</button
    >
    <button type="button" class="cx-btn muted" onclick={stopPicking}>{$_("common.cancel")}</button>
  {:else if list && list.length > 1}
    <button type="button" class="cx-btn muted" data-tip={$_("tip.select_version")} onclick={() => startPicking()}
      ><ListChecks size="1.05em" />{$_("console.versions_pick")}</button
    >
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div onkeydowncapture={onKey}>
  {#if save}
    {#if saves.length > 1 || !$isCloudLoggedIn}
      <div class="cx-vtop">
        {#if saves.length > 1}
          <div class="cx-seg" role="group" aria-label={$_("console.versions_folder")} use:glide>
            {#each saves as s (s.save_id)}
              <button
                type="button"
                aria-pressed={s.save_id === id}
                data-tip={s.local_path}
                onclick={() => (picked = s.save_id)}>{titleOf(s)}</button
              >
            {/each}
          </div>
        {/if}
        <span class="sp"></span>
        {#if !$isCloudLoggedIn && !picking}
          <button
            type="button"
            class="cx-btn muted"
            aria-pressed={trash}
            data-tip={$_("tip.show_recoverable")}
            onclick={() => (trash = !trash)}>{$_("history.show_recoverable")}</button
          >
        {/if}
      </div>
    {/if}
    <FolderBoxes {save} {onChanged} onPruned={() => (again += 1)} />
    {#if !save.orphan && save.local_path}
      <LearnedFiles localPath={save.local_path} gameSlug={save.game_slug} />
    {/if}
  {/if}
  {#if list === null}
    <div class="cx-empty">…</div>
  {:else if list.length === 0}
    <div class="cx-empty">{$_("console.versions_empty")}</div>
  {:else}
    {#if top.length > 0}
      <div class="cx-vhead">
        <div class="cx-grp">{$_("history.group_pinned")}</div>
        {@render severalTools()}
      </div>
      {#each top as v, i (v.version_num)}
        {#if picking}{@render pickRow(v, true)}{:else}{@render row(v, i + 1)}{/if}
      {/each}
    {/if}
    <div class="cx-timeline" class:picking>
      {#each days as d, i (d.key)}
        <div class="cx-vhead">
          <div class="cx-grp">
            {d.label}{#if d.secs > 0}<small>{$_("history.played_time", { values: { time: duration(d.secs) } })}</small
              >{/if}
          </div>
          {#if i === 0 && top.length === 0}{@render severalTools()}{/if}
        </div>
        {#each d.list as v (v.version_num)}
          <div class="it" class:here={v.version_num === here} class:open={opened[v.version_num]}>
            {#if picking}{@render pickRow(v, false)}{:else}{@render row(v, 0)}{/if}
          </div>
        {/each}
      {/each}
    </div>
    {#if !older && rest.length > FIRST}
      <button type="button" class="cx-btn muted cx-volder" onclick={() => (older = true)}
        >{$_("console.versions_older", { values: { n: rest.length - FIRST } })}</button
      >
    {/if}
  {/if}
</div>

<ExportDialog bind:this={exporter} saveId={id ?? ""} slug={save?.game_slug ?? ""} />

<Modal
  open={asking !== null}
  title={!asking
    ? ""
    : asking.length > 1
      ? $_("history.bulk_delete_title", { values: { count: asking.length } })
      : $_($isCloudLoggedIn ? "history.cloud_delete_title" : "history.delete_title", {
          values: { version: asking[0]?.version_num },
        })}
  dismissible={!deleting}
  onClose={() => {
    if (!deleting) asking = null;
  }}
>
  <div class="cx-mstack">
    <p>{$_($isCloudLoggedIn ? "history.cloud_delete_body" : "history.delete_description")}</p>
    {#if securedAsked > 0}<p>{$_("history.delete_secured", { values: { count: securedAsked } })}</p>{/if}
  </div>
  {#snippet footer()}
    <Button variant="muted" onclick={() => (asking = null)} disabled={deleting}>{$_("common.cancel")}</Button>
    <Button variant={$isCloudLoggedIn ? "danger" : "secondary"} onclick={remove} loading={deleting}
      >{$_($isCloudLoggedIn ? "history.cloud_delete_confirm" : "history.send_to_trash")}</Button
    >
  {/snippet}
</Modal>
