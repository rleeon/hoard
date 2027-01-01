<script lang="ts">
  /**
   * The warnings of one tracked folder, as rows of its game's page, with what
   * each one offers: pointing the save at the folder that is the real one,
   * archiving what a mirror put on the server, or putting it off for the
   * session. Same copy as the cards the Panel had.
   *
   * Below them, three the service keeps raising on its own until a backup
   * clears them, so they offer no "later": a folder that looks like the wrong
   * one, a backup that stopped retrying, files the last backup could not read.
   * The old Library showed them on each card; the console had lost them until
   * 13-12-2026.
   */
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import Coded from "../../lib/components/Coded.svelte";
  import { AlertTriangle } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import { backupBlocked, filesUnreadable, wrongPathSuspected } from "../../lib/stores/agent";
  import { auth } from "../../lib/stores/auth";
  import { archiveSaveCloud } from "../../lib/stores/cloud";
  import { dismiss } from "../../lib/stores/dismissedWarnings.svelte";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { formatBytes } from "../../lib/utils/format";
  import { plainError } from "../../lib/utils/plainError";
  import type { SaveWarnings } from "./warnings";

  let {
    w,
    saveId,
    game,
    onFixed,
  }: { w: SaveWarnings; saveId: string; game: string; onFixed: () => void } = $props();

  let busy = $state(false);
  const isCloud = $derived($auth.user?.is_local_server === false);

  /** Last path segment; the whole path is on the line below. Both separators,
   *  since the report crosses machines. */
  function leaf(p: string): string {
    const parts = p.split(/[\\/]+/).filter(Boolean);
    return parts[parts.length - 1] ?? p;
  }

  /** The way out the blocked notice suggests; the notice goes when it lands. */
  async function backUpNow() {
    if (busy) return;
    busy = true;
    try {
      await api.backupNow(saveId);
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      busy = false;
    }
  }

  async function act(work: () => Promise<string>, kind: Parameters<typeof dismiss>[0], saveId: string) {
    if (busy) return;
    busy = true;
    try {
      toastSuccess(await work());
      dismiss(kind, saveId);
      onFixed();
    } catch (e) {
      toastError(typeof e === "string" ? e : (e as Error).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if w.mirror}
  {@const m = w.mirror}
  <div class="cx-row warn">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("mirror.title", { values: { game } })}</div>
      <div class="rd"><Coded text={$_("mirror.body", { values: { tracked: leaf(m.tracked_path), suggested: leaf(m.suggested_path) } })} /></div>
      <div class="rd mono"><PathLink path={m.tracked_path} /> → <PathLink path={m.suggested_path} /></div>
    </div>
    <div class="rc">
      <button
        type="button"
        class="cx-btn"
        disabled={busy}
        onclick={() =>
          act(
            async () => {
              await api.setSaveLocalPath(m.save_id, m.suggested_path);
              return $_("mirror.repointed", { values: { folder: leaf(m.suggested_path) } });
            },
            "mirror",
            m.save_id,
          )}>{$_("mirror.repoint")}</button
      >
      {#if isCloud}
        <button
          type="button"
          class="cx-btn muted"
          disabled={busy}
          data-tip={$_("mirror.archive_title")}
          onclick={() =>
            act(
              async () => {
                const res = await archiveSaveCloud(m.save_id);
                return $_("mirror.archived", { values: { size: formatBytes(res.freed_bytes) } });
              },
              "mirror",
              m.save_id,
            )}>{$_("mirror.archive")}</button
        >
      {/if}
      <button type="button" class="cx-btn muted" onclick={() => dismiss("mirror", m.save_id)}>{$_("mirror.dismiss")}</button>
    </div>
  </div>
{/if}

{#if w.folder}
  {@const f = w.folder}
  <div class="cx-row warn">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("folderkind.title", { values: { game } })}</div>
      <div class="rd">
        {$_(f.kind === "install" && f.keeps_catalog_saves ? "folderkind.install_catalog" : `folderkind.${f.kind}`)}
      </div>
      <div class="rd mono"><PathLink path={f.tracked_path} />{#if f.suggested_path}&nbsp;→ <PathLink path={f.suggested_path} />{/if}</div>
    </div>
    <div class="rc">
      {#if f.suggested_path}
        {@const to = f.suggested_path}
        <button
          type="button"
          class="cx-btn"
          disabled={busy}
          onclick={() =>
            act(
              async () => {
                await api.setSaveLocalPath(f.save_id, to);
                return $_("folderkind.used", { values: { folder: leaf(to) } });
              },
              "folders",
              f.save_id,
            )}>{$_("folderkind.use", { values: { folder: leaf(to) } })}</button
        >
      {/if}
      <button type="button" class="cx-btn muted" onclick={() => dismiss("folders", f.save_id)}
        >{$_("folderkind.dismiss")}</button
      >
    </div>
  </div>
{/if}

{#if w.link}
  {@const l = w.link}
  <div class="cx-row warn">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("links.title", { values: { game } })}</div>
      <div class="rd">{$_("links.body")}</div>
      {#each l.links as k (k.link)}
        <div class="rd mono"><PathLink path={k.link} /> → <PathLink path={k.target} /></div>
      {/each}
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={() => dismiss("links", l.save_id)}>{$_("links.dismiss")}</button>
    </div>
  </div>
{/if}

{#if w.learn}
  {@const l = w.learn}
  <div class="cx-row" class:warn={l.waiting}>
    <div>
      <div class="rt">
        {#if l.waiting}<AlertTriangle size="1em" />{/if}{$_(l.waiting ? "learnwarn.waiting_title" : "learnwarn.seeded_title", {
          values: { game },
        })}
      </div>
      <div class="rd">{$_(l.waiting ? "learnwarn.waiting_body" : "learnwarn.seeded_body")}</div>
      <div class="rd mono"><PathLink path={l.tracked_path} /></div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={() => dismiss("learn", l.save_id)}
        >{$_("folderkind.dismiss")}</button
      >
    </div>
  </div>
{/if}

{#if $wrongPathSuspected[saveId]}
  <div class="cx-row warn">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("library.wrong_path_hint")}</div>
    </div>
  </div>
{/if}

{#if $backupBlocked[saveId]}
  {@const b = $backupBlocked[saveId]}
  <div class="cx-row warn danger">
    <div>
      <div class="rt"><AlertTriangle size="1em" />{$_("library.backup_blocked_hint", { values: { count: b.conflicts } })}</div>
      <div class="rd">{$_("library.backup_blocked_help")}</div>
      <div class="rd said">{$_(plainError(b.error))}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn" disabled={busy} onclick={backUpNow}>{$_("dashboard.back_up")}</button>
    </div>
  </div>
{/if}

{#if $filesUnreadable[saveId]}
  {@const f = $filesUnreadable[saveId]}
  <div class="cx-row warn" class:danger={!f.uploaded}>
    <div>
      <div class="rt">
        <AlertTriangle size="1em" />{f.uploaded
          ? $_("library.files_unreadable_hint", { values: { count: f.count } })
          : $_("library.files_unreadable_none_hint")}
      </div>
      <div class="rd mono"><PathLink path={f.path} /></div>
      <div class="rd said">{$_(plainError(f.error))}</div>
    </div>
  </div>
{/if}

<style>
  /* Written to follow a colon. */
  .said::first-letter {
    text-transform: uppercase;
  }
</style>
