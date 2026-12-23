<script lang="ts">
  /**
   * The "updating Hoard" screen: what makes the app update **when you open it**,
   * the way Steam or Discord do.
   *
   * It only appears when there is no alternative, and there are three distinct
   * reasons:
   *
   * 1. **The deadline ran out** (`mandatory`). The service has spent two days
   *    trying to apply something that needs somebody present (a `.deb` that wants
   *    polkit, a `.dmg` that wants a hand) and here is that somebody. It cannot be
   *    closed: it is the step the deadline exists to provoke.
   * 2. **The service already updated and this window fell behind.** That happens by
   *    design: the service swaps the binaries quietly and restarts, but it cannot
   *    touch an open window. Without this notice the user stays on the old version
   *    until they close the app themselves.
   * 3. **It is being applied right now.** It does not block for the fun of it: the
   *    binaries are being replaced underneath, and letting somebody keep clicking in
   *    an app whose engine is restarting only produces errors that mean nothing.
   *
   * What it does **not** do: appear every time a version ships. The normal case is
   * silent (the service downloads and applies, and the user finds out from the
   * version number); the "something is ready and it is optional" case is the usual
   * amber badge in the sidebar. A modal per release would be the opposite
   * problem.
   */
  import { onMount } from "svelte";
  import { _ } from "svelte-i18n";
  import { Download, RotateCw } from "@lucide/svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { navPopup } from "../actions/spatialNav";
  import { portal } from "../../console/portal";
  import Glyph from "../../console/Glyph.svelte";

  import {
    applyStagedUpdate,
    fetchServiceUpdate,
    serviceUpdate,
    windowIsBehind,
    type UpdateState,
  } from "../stores/updates";
  import { APP_VERSION } from "../version";
  import { debugUpdateGate, type GatePreview } from "../stores/debug";

  /** How often it asks again while an update is moving or the gate is on screen.
   *  Short on purpose: the user is staring at a bar that does not move. */
  const TICK_MS = 2_000;
  /** Cadence when everything is quiet, just to notice a background service relief
   *  while the window stays open for hours. */
  const IDLE_TICK_MS = 60_000;

  let working = $state(false);
  let failed = $state<string | null>(null);

  // One of the screen's faces opened from the debug panel, with nothing
  // behind it: every button and Escape only close it.
  const preview = $derived($debugUpdateGate);
  function previewState(face: GatePreview): UpdateState {
    const next = "9.9.9";
    return {
      current: face === "restart" ? next : APP_VERSION,
      latest: next,
      staged: next,
      phase: { phase: face === "installing" ? "applying" : face === "restart" ? "up_to_date" : "ready" },
      deadline: null,
      mandatory: face !== "restart",
      unattended: false,
      last_error: null,
    };
  }
  const svc = $derived<UpdateState | null>(preview ? previewState(preview) : $serviceUpdate);
  const phase = $derived(svc?.phase.phase ?? "up_to_date");

  /** This window is running an older binary than the service's. */
  const behind = $derived(windowIsBehind(svc, APP_VERSION));

  /** The service is touching the binaries right now. */
  const busy = $derived(phase === "applying" || phase === "restarting");

  /** Is anything shown? */
  const visible = $derived(
    !!svc && (svc.mandatory || behind || busy || working),
  );

  /** Fast 2 s polling only while an update is in flight or blocking the window. */
  const active = $derived(
    visible ||
      phase === "downloading" ||
      phase === "ready" ||
      phase === "waiting",
  );

  /** Can it be closed? Only the "it already updated, restart whenever you like"
   *  case takes a no; a passed deadline and an install in progress do not. */
  const dismissible = $derived(behind && !svc?.mandatory && !busy);
  let dismissed = $state(false);

  const showing = $derived(visible && !(dismissible && dismissed));

  onMount(() => {
    void nudgeOnOpen();
    const onVisible = () => {
      if (!document.hidden) void fetchServiceUpdate();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  });

  $effect(() => {
    const ms = active ? TICK_MS : IDLE_TICK_MS;
    const id = setInterval(() => {
      if (!document.hidden) void fetchServiceUpdate();
    }, ms);
    return () => clearInterval(id);
  });

  /**
   * "Update it when it opens", literally.
   *
   * Almost always there is nothing to do here: the service applied the update before
   * anybody opened anything, so this window **already is** the new one. This covers
   * the gap where the service had it downloaded and was waiting for its next cycle,
   * or waiting for you to close a game. Opening the app is the signal that now is a
   * good moment.
   *
   * Only when it applies itself (`unattended`): no dialogs, no privileges, nothing
   * to approve. The route that needs a human is offered, not fired, and when the
   * deadline passes it is this same component that covers the screen and asks.
   */
  async function nudgeOnOpen() {
    const s = await fetchServiceUpdate();
    if (!s || !s.unattended || !s.staged) return;
    if (s.phase.phase !== "ready" && s.phase.phase !== "waiting") return;
    try {
      await applyStagedUpdate(s.staged);
    } catch (e) {
      // Silent on purpose: nobody asked for this, so nobody deserves an error over
      // it. The service's background cycle retries.
      console.warn("update nudge on open failed:", e);
    }
  }

  async function install() {
    if (preview) return debugUpdateGate.set(null);
    working = true;
    failed = null;
    try {
      await applyStagedUpdate(svc?.latest ?? undefined);
    } catch (e) {
      // The common case here is not the updater failing: it is the user cancelling
      // the privilege dialog. It is said, and a retry is offered, rather than
      // leaving the screen spinning for ever.
      failed = e instanceof Error ? e.message : String(e);
      working = false;
    }
  }

  async function restartApp() {
    if (preview) return debugUpdateGate.set(null);
    try {
      await invoke("restart_app");
    } catch (e) {
      console.warn("relaunch failed:", e);
      failed = e instanceof Error ? e.message : String(e);
    }
  }

  /** The headline, which is the only part almost nobody will read in full. */
  const title = $derived(
    busy || working
      ? $_("update_gate.installing_title")
      : behind
        ? $_("update_gate.restart_title")
        : $_("update_gate.required_title"),
  );

  /** The version it is about: the one already running behind this window, or
   *  the one waiting to go in. */
  const version = $derived(behind ? (svc?.current ?? "") : (svc?.latest ?? svc?.current ?? ""));

  const body = $derived(
    busy || working
      ? $_("update_gate.installing_body")
      : behind
        ? $_("update_gate.restart_body", {
            values: { version: svc?.current ?? "" },
          })
        : $_("update_gate.required_body", {
            values: { version: svc?.latest ?? "" },
          }),
  );
</script>

{#if showing}
  <!-- Over everything, dialogs included: when this is on screen nothing
       underneath can carry on. The whole window, the way a console says it
       is updating, not a box over an app that no longer works. -->
  <div use:portal>
    <div
      class="cx cx-gate"
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-gate-title"
      tabindex="-1"
      use:navPopup={() => (preview ? debugUpdateGate.set(null) : dismissible && (dismissed = true))}
    >
      <div class="in">
        {#if version}<div class="brand">Hoard <em>{version}</em></div>{/if}
        <h1 id="update-gate-title">{title}</h1>
        <p>{body}</p>

        {#if busy || working}
          <!-- The service does not say how far along it is: a bar that moves
               says it is not stuck without making up a number. -->
          <div class="bar" role="progressbar" aria-label={title}><i></i></div>
        {:else}
          {#if failed}<p class="err">{failed}</p>{/if}
          <div class="acts">
            {#if behind}
              {#if dismissible}
                <button type="button" class="cx-btn muted" onclick={() => (preview ? debugUpdateGate.set(null) : (dismissed = true))}
                  ><Glyph btn="b" />{$_("update_gate.later")}</button
                >
              {/if}
              <button type="button" class="cx-btn" data-nav-start onclick={restartApp}
                ><Glyph btn="a" /><RotateCw size="1.05em" />{$_("update_gate.restart_now")}</button
              >
            {:else}
              <button type="button" class="cx-btn" data-nav-start onclick={install}
                ><Glyph btn="a" /><Download size="1.05em" />{$_("update_gate.install_now")}</button
              >
            {/if}
          </div>
          {#if !behind}<p class="hint">{$_("update_gate.privileges_hint")}</p>{/if}
        {/if}
      </div>
    </div>
  </div>
{/if}
