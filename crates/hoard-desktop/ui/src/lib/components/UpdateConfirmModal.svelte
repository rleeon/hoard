<script lang="ts">
  /**
   * Confirmation dialog for the in-app update flow.
   *
   * The sidebar shows a small amber "alert" button when GitHub reports a
   * newer release. Clicking it opens this modal:
   *   - an "update needed" heading plus a one-line context line.
   *   - Yes: downloads the asset and launches the OS installer. For server
   *     updates we don't auto-run anything (the server doesn't self-update);
   *     we just show the `hoard-server upgrade` command.
   *   - No: closes it. Neither is coloured: "No" is no danger, and green is
   *     Play's alone.
   *
   * The component owns its own "installing" lifecycle so the parent doesn't
   * have to thread loading state through props.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { Download } from "@lucide/svelte";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import {
    applyDesktopUpdate,
    applyServerUpdate,
    checkForUpdates,
    type UpdateReport,
  } from "../stores/updates";
  import { toastInfo, toastSuccess } from "../stores/toasts";
  import { showError } from "../stores/error_dialog";
  import { auth } from "../stores/auth";

  type Props = {
    open: boolean;
    report: UpdateReport | null;
    onClose: () => void;
  };
  let { open, report, onClose }: Props = $props();

  // We don't depend on `@tauri-apps/plugin-os` (not installed in this
  // workspace as of 1.5.3). The desktop WebView's UA string always carries
  // the host OS family, that's good enough to gate a Linux-only pkexec
  // call. Hydrated in `onMount` to keep SSR-safe even though Tauri runs
  // CSR exclusively.
  let platformName = $state("");
  onMount(() => {
    const ua =
      typeof navigator !== "undefined" ? navigator.userAgent : "";
    if (/Linux/i.test(ua)) platformName = "linux";
    else if (/Windows/i.test(ua)) platformName = "windows";
    else if (/Mac OS X|Macintosh/i.test(ua)) platformName = "macos";
    else platformName = "";
  });

  // We treat the modal as serving one of two purposes:
  //   - clientUpdate: the desktop app itself is behind, so green Yes installs.
  //   - serverUpdate: the user's self-hosted server is behind, so green Yes just
  //     copies `hoard-server upgrade` to clipboard, because we have no remote
  //     execute story (and the user said the server must not self-update).
  // If both are available we show the client first; user can re-open later.
  const isClient = $derived(report?.client.available === true);
  const isServer = $derived(
    !isClient && report?.server?.available === true,
  );

  const targetVersion = $derived(
    isClient
      ? (report?.client.latest ?? "?")
      : (report?.server?.latest ?? "?"),
  );
  const currentVersion = $derived(
    isClient
      ? (report?.client.current ?? "?")
      : (report?.server?.current ?? "?"),
  );

  // The pkexec-based in-app server upgrade only makes sense when the
  // server lives on this same Linux box; for remote servers we keep the
  // copy-command fallback so the user pastes it over SSH. Mirrors the
  // gate `handleServerInAppUpgrade` uses in Settings.svelte.
  const canRunServerUpgrade = $derived(
    $auth.user?.is_local_server === true && platformName === "linux",
  );

  let installing = $state(false);
  let busy = $state(false);

  async function onYes() {
    if (installing) return;
    if (isClient) {
      installing = true;
      try {
        const r = await applyDesktopUpdate(report?.client.latest ?? undefined);
        if (r.kind === "superseded") {
          // A newer release landed since the modal opened. We didn't install
          // the stale one, refresh the report so the badge/modal now point at
          // the latest, and tell the user to confirm again for that version.
          toastInfo(
            $_("updates.superseded", { values: { latest: r.latest } }),
          );
          await checkForUpdates().catch(() => {});
        } else if (r.kind === "installer_launched") {
          toastInfo($_("updates.installer_launched"));
        } else {
          toastInfo(
            $_("updates.downloaded_manual", { values: { path: r.path } }),
          );
        }
        onClose();
      } catch (e) {
        // `apply_desktop_update` returns `Result<_, AppError>` since 1.5.3,
        // the invoke bridge serialises that to `{ title, body, detail }`.
        // `showError` also accepts raw strings as a retrocompat fallback for
        // any pre-migration code path that still throws plain text.
        showError(e);
        onClose();
      } finally {
        installing = false;
      }
    } else if (isServer) {
      if (canRunServerUpgrade) {
        await runServerUpgrade();
      } else {
        await copyServerCommand();
      }
    } else {
      onClose();
    }
  }

  /**
   * Local Linux server: drive the in-app `pkexec hoard-server upgrade`
   * flow. Mirrors `handleServerInAppUpgrade` in Settings.svelte but
   * routes failures through the structured `showError` dialog (which is
   * what `apply_server_update` returns since P-D153-1).
   */
  async function runServerUpgrade() {
    if (busy) return;
    busy = true;
    try {
      const outcome = await applyServerUpdate();
      if (outcome.kind === "upgraded_and_restarted") {
        toastSuccess($_("updates.server_upgrade_success"));
      } else if (outcome.kind === "upgraded") {
        toastInfo($_("updates.server_upgrade_partial"));
      }
      onClose();
    } catch (e) {
      showError(e);
      onClose();
    } finally {
      busy = false;
    }
  }

  /** Remote server (or non-Linux client): keep the copy-command fallback. */
  async function copyServerCommand() {
    try {
      await navigator.clipboard.writeText("sudo hoard-server upgrade");
      toastSuccess($_("updates.server_command_copied"));
    } catch {
      toastInfo($_("updates.server_command_manual"));
    }
    onClose();
  }
</script>

<Modal
  {open}
  title={$_("updates.confirm_title")}
  description={$_("updates.needs_update")}
  dismissible={!installing}
  {onClose}
>
  <div class="cx-mstack">
    {#if isClient}
      <div class="cx-row">
        <div class="min-w-0 flex-1">
          <div class="rt">Hoard {currentVersion} → {targetVersion}</div>
          <div class="rd">{$_("updates.client_note")}</div>
        </div>
      </div>
    {:else if isServer}
      <p>
        {$_("updates.server_body", {
          values: { current: currentVersion, latest: targetVersion },
        })}
      </p>
      <pre class="cx-code">sudo hoard-server upgrade</pre>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="muted" onclick={onClose} disabled={installing || busy}>
      {$_("updates.no")}
    </Button>
    {#if isServer && canRunServerUpgrade}
      <Button onclick={onYes} loading={busy}>
        {busy ? $_("updates.installing") : $_("updates.server_upgrade_button")}
      </Button>
    {:else if isClient}
      <Button onclick={onYes} loading={installing} disabled={busy}>
        {#if !installing}<Download size="1.05em" />{/if}
        {installing
          ? $_("updates.installing")
          : $_("updates.yes_install", { values: { latest: targetVersion } })}
      </Button>
    {:else}
      <Button onclick={onYes} disabled={busy}>
        {$_("updates.yes")}
      </Button>
    {/if}
  {/snippet}
</Modal>
