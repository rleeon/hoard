<script lang="ts">
  /**
   * Proton for the Windows games Hoard starts itself, Linux only. GE-Proton
   * goes into Steam's own folder of extra Protons, so Steam offers it too once
   * it restarts; umu is what runs it outside Steam. The service downloads, so a
   * download carries on with this page closed, and the page follows it while
   * one runs. What another program or the user put in place is listed but
   * never removed from here.
   */
  import { onDestroy, onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import PathLink from "../../lib/components/PathLink.svelte";
  import { FolderOpen } from "@lucide/svelte";
  import * as api from "../../lib/api";
  import type { CompatToolKind, CompatTools } from "../../lib/api";
  import { toastError, toastSuccess } from "../../lib/stores/toasts";
  import { formatBytes } from "../../lib/utils/format";
  import { errorText } from "./prefs";

  const KINDS: { id: CompatToolKind; name: string; desc: string; tip: string }[] = [
    { id: "ge-proton", name: "GE-Proton", desc: "console.proton_ge_desc", tip: "tip.proton_ge" },
    { id: "umu", name: "umu-launcher", desc: "console.proton_umu_desc", tip: "tip.proton_umu" },
  ];

  let status = $state<CompatTools | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let alive = true;

  async function load(online: boolean) {
    try {
      const s = await api.compatTools(online);
      // The newest of each comes only online: an offline look keeps them.
      status = online || !status ? s : { ...s, latest: status.latest };
    } catch (e) {
      if (online) toastError(errorText(e));
    }
  }

  const running = $derived(status?.job != null && status.job.stage !== "done" && status.job.stage !== "failed");
  let watched = $state(false);

  /** While a download runs, every 700 ms; its end said once. */
  function follow() {
    clearTimeout(timer);
    if (!alive) return;
    timer = setTimeout(async () => {
      await load(false);
      const job = status?.job;
      if (job && (job.stage === "done" || job.stage === "failed")) {
        if (watched) {
          watched = false;
          if (job.stage === "done") toastSuccess($_("console.proton_installed", { values: { version: job.version } }));
          else toastError(job.error ?? $_("console.proton_failed"));
        }
        return;
      }
      follow();
    }, 700);
  }

  onMount(async () => {
    await load(false);
    if (running) {
      watched = true;
      follow();
    }
    await load(true);
  });
  onDestroy(() => {
    alive = false;
    clearTimeout(timer);
  });

  async function install(kind: CompatToolKind) {
    try {
      await api.compatInstall(kind);
      watched = true;
      await load(false);
      follow();
    } catch (e) {
      toastError(errorText(e));
    }
  }

  // ---- removing, asked twice
  let armed = $state<string | null>(null);
  let armTimer: ReturnType<typeof setTimeout> | undefined;
  async function remove(kind: CompatToolKind, version: string) {
    const key = `${kind}:${version}`;
    if (armed !== key) {
      armed = key;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    try {
      await api.compatRemove(kind, version);
      await load(false);
    } catch (e) {
      toastError(errorText(e));
    }
  }

  const installedOf = (kind: CompatToolKind) => status?.installed.filter((i) => i.kind === kind) ?? [];
  const latestOf = (kind: CompatToolKind) => status?.latest.find((l) => l.kind === kind) ?? null;
  const hasLatest = (kind: CompatToolKind) => {
    const l = latestOf(kind);
    return l != null && installedOf(kind).some((i) => i.version === l.version);
  };
  const jobOf = (kind: CompatToolKind) => (running && status?.job?.kind === kind ? status.job : null);
  const percent = (done: number, total: number) => (total > 0 ? Math.floor((done * 100) / total) : 0);
  const folderOf = (path: string) => path.slice(0, Math.max(path.lastIndexOf("/"), 0));
</script>

{#each KINDS as k (k.id)}
  {@const job = jobOf(k.id)}
  {@const latest = latestOf(k.id)}
  {@const here = installedOf(k.id)}
  <div class="cx-row" data-tip={$_(k.tip)}>
    <div>
      <div class="rt">{k.name}</div>
      <div class="rd">{$_(k.desc)}</div>
    </div>
    <div class="rc">
      {#if job}
        <span class="cx-size">
          {#if job.stage === "unpack"}
            {$_("console.proton_unpacking")}
          {:else if job.total > 0}
            {$_("console.proton_downloading", { values: { percent: percent(job.done, job.total) } })}
          {:else}
            {$_("console.proton_asking")}
          {/if}
        </span>
      {:else if k.id === "umu" && status && !status.python}
        <span class="cx-size">{$_("console.proton_needs_python")}</span>
      {:else if latest && !hasLatest(k.id)}
        <button type="button" class="cx-btn" disabled={running} onclick={() => install(k.id)}
          >{$_(here.length > 0 ? "console.proton_update" : "console.proton_install", {
            values: { version: latest.version, size: formatBytes(latest.bytes) },
          })}</button
        >
      {:else if latest}
        <span class="cx-size">{$_("console.proton_current")}</span>
      {:else}
        <span class="cx-size">…</span>
      {/if}
    </div>
  </div>
  {#each here as i (i.path)}
    <div class="cx-row">
      <div>
        <div class="rt">{i.version || k.name}</div>
        <div class="rd mono"><PathLink path={i.path} /></div>
      </div>
      <div class="rc">
        <button
          type="button"
          class="cx-btn muted"
          data-tip={$_("tip.open_folder")}
          onclick={() => api.openFolder(folderOf(i.path))}
          ><FolderOpen size="1.05em" />{$_("console.proton_open")}</button
        >
        {#if i.by_hoard}
          <button type="button" class="cx-btn muted" disabled={running} onclick={() => remove(k.id, i.version)}
            >{armed === `${k.id}:${i.version}` ? $_("console.space_confirm") : $_("console.proton_remove")}</button
          >
        {/if}
      </div>
    </div>
  {/each}
{/each}

{#if status?.job?.stage === "failed" && status.job.error}
  <div class="cx-row cx-note">
    <div>
      <div class="rt">{$_("console.proton_failed")}</div>
      <div class="rd">{status.job.error}</div>
    </div>
  </div>
{/if}

<style>
  .cx-note {
    border-color: var(--acc-line);
  }
</style>
