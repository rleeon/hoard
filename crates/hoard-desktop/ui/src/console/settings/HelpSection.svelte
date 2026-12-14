<script lang="ts">
  // Hoard-help, in Settings: a bug or an idea, with whatever files help, sent
  // to us. Same destination from a Cloud install and a self-hosted one; the
  // line under the title says so, and says what happens to it.
  //
  // Files come in three ways: the picker, dropped on the window (Tauri hands
  // over real paths, which the webview's own drop event does not), and a
  // screenshot pasted with Ctrl+V, which is written to a temp file first so
  // it travels like the rest.
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { glide } from "../glide";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import {
    Image as ImageIcon,
    Film,
    FileArchive,
    FileText,
    File as FileIcon,
    X,
    Send,
    Check,
  } from "@lucide/svelte";
  import {
    feedbackSend,
    feedbackDescribeFiles,
    feedbackStashImage,
    feedbackLogsPreview,
    feedbackServerLogsPreview,
    FEEDBACK_MAX_FILE_BYTES,
    FEEDBACK_MAX_REPORT_BYTES,
    FEEDBACK_MAX_FILES,
    type FeedbackKind,
    type PickedFile,
  } from "../../lib/api";
  import { fmtBytes } from "../../lib/pro/lib";
  import { cloud } from "../../lib/stores/cloud";
  import { auth } from "../../lib/stores/auth";
  import { toastError } from "../../lib/stores/toasts";
  import { formatCloudError } from "../../lib/utils/cloudErrors";

  let kind = $state<FeedbackKind>("bug");
  let message = $state("");
  let contact = $state("");
  let files = $state<PickedFile[]>([]);
  let attachLogs = $state(true);

  let logsOpen = $state(false);
  let logsText = $state<string | null>(null);

  // The self-hosted server's own log. Off by default: it is everybody's
  // activity on that server, and only its admin can read it.
  let attachServerLogs = $state(false);
  let serverLogsOpen = $state(false);
  let serverLogsText = $state<string | null>(null);
  let serverLogsError = $state<string | null>(null);

  let dragging = $state(false);
  let sending = $state(false);
  let progress = $state<{ sent: number; total: number } | null>(null);
  let error = $state<string | null>(null);
  let sentId = $state<string | null>(null);
  let pasted = 0;

  const mode = $derived(
    $cloud.account ? "cloud" : $auth.user ? "selfhosted" : "none",
  ) as "cloud" | "selfhosted" | "none";
  const selfHosted = $derived(!!$auth.user);
  const serverAdmin = $derived($auth.user?.is_admin ?? false);
  const totalBytes = $derived(files.reduce((a, f) => a + f.size, 0));
  const pct = $derived(
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.sent / progress.total) * 100))
      : 0,
  );

  // The limits are round numbers of MiB; `fmtBytes` would print "90.0 MB".
  const mb = (n: number) => `${Math.round(n / 1024 / 1024)} MB`;

  function setKind(k: FeedbackKind) {
    kind = k;
    // Logs help with a bug and are noise on an idea; the switch is still theirs.
    attachLogs = k === "bug";
  }

  function iconFor(name: string) {
    const ext = name.split(".").pop()?.toLowerCase() ?? "";
    if (["png", "jpg", "jpeg", "gif", "webp", "bmp"].includes(ext)) return ImageIcon;
    if (["mp4", "mov", "mkv", "webm", "avi"].includes(ext)) return Film;
    if (["zip", "7z", "rar", "gz", "tar", "xz", "zst"].includes(ext)) return FileArchive;
    if (["txt", "log", "json", "md", "toml", "ini", "cfg"].includes(ext)) return FileText;
    return FileIcon;
  }

  /** Adds what fits and says why the rest did not. Checked here so a 2 GB
   *  video is turned away at once, not after a minute of uploading. */
  function accept(incoming: PickedFile[]) {
    let next = [...files];
    for (const f of incoming) {
      if (next.some((x) => x.path === f.path)) continue;
      if (f.size > FEEDBACK_MAX_FILE_BYTES) {
        toastError(
          $_("help.file_too_big", {
            values: { name: f.name, max: mb(FEEDBACK_MAX_FILE_BYTES) },
          }),
        );
        continue;
      }
      if (next.length >= FEEDBACK_MAX_FILES) {
        toastError($_("help.err_too_many"));
        break;
      }
      if (next.reduce((a, x) => a + x.size, 0) + f.size > FEEDBACK_MAX_REPORT_BYTES) {
        toastError($_("help.err_total_large"));
        continue;
      }
      next.push(f);
    }
    files = next;
  }

  async function addPaths(paths: string[]) {
    if (paths.length === 0) return;
    accept(await feedbackDescribeFiles(paths));
  }

  async function pick() {
    const picked = await openDialog({ multiple: true, directory: false });
    if (!picked) return;
    await addPaths(Array.isArray(picked) ? picked : [picked]);
  }

  function remove(path: string) {
    files = files.filter((f) => f.path !== path);
  }

  function toBase64(buf: ArrayBuffer): string {
    const bytes = new Uint8Array(buf);
    let bin = "";
    for (let i = 0; i < bytes.length; i += 0x8000) {
      bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    }
    return btoa(bin);
  }

  async function onPaste(e: ClipboardEvent) {
    if (sentId) return;
    const items = [...(e.clipboardData?.items ?? [])].filter((i) =>
      i.type.startsWith("image/"),
    );
    if (items.length === 0) return;
    e.preventDefault();
    for (const item of items) {
      const blob = item.getAsFile();
      if (!blob) continue;
      const ext = item.type.split("/")[1]?.replace("jpeg", "jpg") || "png";
      pasted += 1;
      try {
        const f = await feedbackStashImage(
          `screenshot-${pasted}.${ext}`,
          toBase64(await blob.arrayBuffer()),
        );
        accept([f]);
      } catch (err) {
        toastError(formatCloudError(err));
      }
    }
  }

  async function toggleLogs() {
    logsOpen = !logsOpen;
    if (logsOpen && logsText === null) {
      try {
        logsText = await feedbackLogsPreview();
      } catch {
        logsText = "";
      }
    }
  }

  /** Fetched once and kept: what the preview shows is what will travel. A
   *  refusal (not the admin, a server too old) turns the switch back off and
   *  says why, instead of failing the send later. */
  async function loadServerLogs(): Promise<boolean> {
    if (serverLogsText !== null) return true;
    try {
      serverLogsText = await feedbackServerLogsPreview();
      serverLogsError = null;
      return true;
    } catch (err) {
      serverLogsError = formatCloudError(err);
      return false;
    }
  }

  async function switchServerLogs() {
    if (attachServerLogs) {
      attachServerLogs = false;
      return;
    }
    attachServerLogs = await loadServerLogs();
  }

  async function toggleServerLogs() {
    serverLogsOpen = !serverLogsOpen;
    if (serverLogsOpen) await loadServerLogs();
  }

  async function send() {
    if (sending) return;
    error = null;
    if (!message.trim()) {
      error = $_("help.err_empty");
      return;
    }
    sending = true;
    progress = null;
    try {
      sentId = await feedbackSend({
        kind,
        message,
        contact: contact.trim() || null,
        mode,
        files: files.map((f) => f.path),
        attach_logs: attachLogs,
        attach_server_logs: selfHosted && serverAdmin && attachServerLogs,
      });
    } catch (err) {
      error = formatCloudError(err);
    } finally {
      sending = false;
    }
  }

  function reset() {
    kind = "bug";
    message = "";
    contact = "";
    files = [];
    attachLogs = true;
    logsOpen = false;
    logsText = null;
    attachServerLogs = false;
    serverLogsOpen = false;
    serverLogsText = null;
    serverLogsError = null;
    progress = null;
    error = null;
    sentId = null;
  }

  onMount(() => {
    const unlisteners: Promise<UnlistenFn>[] = [
      listen<{ sent: number; total: number }>("feedback://progress", (e) => {
        progress = e.payload;
      }),
      getCurrentWebview().onDragDropEvent((e) => {
        if (sentId || sending) return;
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") dragging = true;
        else if (p.type === "leave") dragging = false;
        else if (p.type === "drop") {
          dragging = false;
          addPaths(p.paths).catch((err) => toastError(formatCloudError(err)));
        }
      }),
    ];
    return () => {
      for (const u of unlisteners) u.then((f) => f()).catch(() => {});
    };
  });
</script>

<svelte:window onpaste={onPaste} />

<p class="cx-lead">{$_("help.subtitle")}</p>

{#if sentId}
  <div class="cx-row">
    <div>
      <div class="rt"><Check size="1em" />{$_("help.sent_title")}</div>
      <div class="rd">{$_("help.sent_body")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn" onclick={reset}>{$_("help.send_another")}</button>
    </div>
  </div>
{:else}
  <div class="cx-grp">{$_("help.message_label")}</div>
  <div class="cx-helpkind cx-seg" role="group" use:glide>
    {#each [["bug", "help.kind_bug"], ["idea", "help.kind_idea"]] as const as [k, label] (k)}
      <button type="button" aria-pressed={kind === k} onclick={() => setKind(k)}>{$_(label)}</button>
    {/each}
  </div>
  <textarea
    class="cx-input cx-textarea"
    bind:value={message}
    disabled={sending}
    rows="7"
    maxlength="20000"
    placeholder={$_(kind === "bug" ? "help.placeholder_bug" : "help.placeholder_idea")}
  ></textarea>
  <div class="cx-row">
    <div>
      <div class="rt">{$_("help.contact_label")}</div>
      {#if mode === "cloud"}<div class="rd">{$_("help.contact_hint_cloud")}</div>{/if}
    </div>
    <div class="rc">
      <input
        class="cx-input"
        type="text"
        bind:value={contact}
        disabled={sending}
        maxlength="200"
        placeholder={$_("help.contact_placeholder")}
      />
    </div>
  </div>

  <div class="cx-grp">
    {$_("help.files_title")}{#if files.length > 0}&nbsp;· {fmtBytes(totalBytes)} / {mb(FEEDBACK_MAX_REPORT_BYTES)}{/if}
  </div>
  <div class="cx-row" class:drag={dragging}>
    <div>
      <div class="rt">{$_("help.files_hint")}</div>
      <div class="rd">
        {$_("help.files_limits", {
          values: { files: FEEDBACK_MAX_FILES, per: mb(FEEDBACK_MAX_FILE_BYTES), total: mb(FEEDBACK_MAX_REPORT_BYTES) },
        })}
      </div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" disabled={sending} onclick={pick}>{$_("help.files_pick")}</button>
    </div>
  </div>
  {#each files as f (f.path)}
    {@const Icon = iconFor(f.name)}
    <div class="cx-row">
      <div>
        <div class="rt" data-tip={f.path}><Icon size="1em" />{f.name}</div>
        <div class="rd">{fmtBytes(f.size)}</div>
      </div>
      <div class="rc">
        <button
          type="button"
          class="cx-btn muted"
          disabled={sending}
          aria-label={$_("help.remove_file")}
          onclick={() => remove(f.path)}><X size="1.05em" /></button
        >
      </div>
    </div>
  {/each}

  <div class="cx-row" data-tip={$_("tip.help_logs")}>
    <div>
      <div class="rt">{$_("help.logs_label")}</div>
      <div class="rd">{$_("help.logs_hint")}</div>
    </div>
    <div class="rc">
      <button type="button" class="cx-btn muted" onclick={toggleLogs}
        >{logsOpen ? $_("help.logs_hide") : $_("help.logs_show")}</button
      >
      <button
        type="button"
        class="cx-sw"
        role="switch"
        aria-checked={attachLogs}
        aria-label={$_("help.logs_label")}
        onclick={() => (attachLogs = !attachLogs)}
      ></button>
    </div>
  </div>
  {#if logsOpen}
    <pre class="cx-trace mono">{logsText === null ? "…" : logsText.trim() || $_("help.logs_empty")}</pre>
  {/if}

  {#if selfHosted}
    <div class="cx-row">
      <div>
        <div class="rt">{$_("help.server_logs_label")}</div>
        <div class="rd">{serverAdmin ? $_("help.server_logs_hint") : $_("help.server_logs_err_admin")}</div>
        {#if serverLogsError}<div class="rd warn">{serverLogsError}</div>{/if}
      </div>
      <div class="rc">
        {#if serverAdmin}
          <button type="button" class="cx-btn muted" onclick={toggleServerLogs}
            >{serverLogsOpen ? $_("help.logs_hide") : $_("help.logs_show")}</button
          >
        {/if}
        <button
          type="button"
          class="cx-sw"
          role="switch"
          aria-checked={attachServerLogs}
          aria-label={$_("help.server_logs_label")}
          disabled={!serverAdmin || sending}
          onclick={switchServerLogs}
        ></button>
      </div>
    </div>
    {#if serverLogsOpen && serverAdmin && !serverLogsError}
      <pre class="cx-trace mono">{serverLogsText === null ? "…" : serverLogsText.trim() || $_("help.logs_empty")}</pre>
    {/if}
  {/if}

  {#if error}<div class="cx-row warn"><div><div class="rt">{error}</div></div></div>{/if}

  <div class="cx-stepacts cx-helpsend">
    <button type="button" class="cx-btn" disabled={sending} data-tip={$_("tip.send_feedback")} onclick={send}>
      <Send size="1.05em" />
      {#if sending}
        {$_("help.sending")}{#if progress && progress.total > 0}&nbsp;{pct}%{/if}
      {:else}
        {$_("help.send")}
      {/if}
    </button>
  </div>
{/if}
