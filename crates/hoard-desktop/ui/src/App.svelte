<script lang="ts">
  // svelte-spa-router 5 dropped the `location`/`querystring`/`params` stores and
  // replaced them with the `router` object, which is rune-based state: reading
  // `router.location` inside a `$derived`, an `$effect` or the markup is already
  // reactive, with no `$` subscription.
  import Router, { push, replace, router } from "svelte-spa-router";
  import { onMount, onDestroy } from "svelte";
  import { fly } from "svelte/transition";
  import { _ } from "svelte-i18n";

  // The routes are loaded on demand. Importing them statically put every screen
  // into the entry chunk, so starting up parsed half the application before
  // painting the first one. Every `import()` is a chunk Vite splits out and the
  // router asks for when it needs it; see `routes` below.
  import { wrap } from "svelte-spa-router/wrap";
  import RouteFallback from "./lib/components/RouteFallback.svelte";

  // The first steps and the console; every app route is the console's.
  const loadLanguage = () => import("./console/setup/Language.svelte");
  const loadAge = () => import("./console/setup/Age.svelte");
  const loadSteam = () => import("./console/setup/Steam.svelte");
  const loadChooseMode = () => import("./console/setup/Choose.svelte");
  const loadTerms = () => import("./console/setup/Terms.svelte");
  const loadServerSetup = () => import("./console/setup/Server.svelte");
  const loadTokenSetup = () => import("./console/setup/Token.svelte");
  const loadOnboardingDone = () => import("./console/setup/Done.svelte");
  const loadConsole = () => import("./console/Console.svelte");
  import { openSettings } from "./console/settings/open";
  /** Sugar so `loadingComponent` is not repeated on every route. */
  const lazy = (asyncComponent: () => Promise<unknown>) =>
    wrap({
      asyncComponent: asyncComponent as never,
      loadingComponent: RouteFallback as never,
    });

  import Toaster from "./lib/components/Toaster.svelte";
  import ScaleBadge from "./lib/components/ScaleBadge.svelte";
  import TourOverlay from "./lib/components/TourOverlay.svelte";
  import AccountDeletedModal from "./lib/components/AccountDeletedModal.svelte";
  import EyePanel from "./lib/components/EyePanel.svelte";
  import LanguageMenu from "./console/LanguageMenu.svelte";
  import NotificationsPanel from "./lib/components/NotificationsPanel.svelte";
  import { initServerNotifications } from "./lib/stores/notifications";
  import { tagOs, tagPaint } from "./lib/os";
  import {
    loadTourSeen,
    loadWelcomeSeen,
    markTourSeen,
    markWelcomeSeen,
  } from "./lib/stores/onboarding";
  import Welcome from "./console/Welcome.svelte";
  import {
    welcomeAgain,
    welcomePages,
    welcomeRead,
    welcomeStart,
    type WelcomePage,
  } from "./console/welcome";
  import UpdateConfirmModal from "./lib/components/UpdateConfirmModal.svelte";
  import ErrorDialog from "./lib/components/ErrorDialog.svelte";
  import UpdateGate from "./lib/components/UpdateGate.svelte";
  
  import ActivityFeed from "./lib/components/ActivityFeed.svelte";
  import StorageFullBanner from "./lib/components/StorageFullBanner.svelte";
  import PassReminderBanner from "./lib/components/PassReminderBanner.svelte";
  
  import {
    subscribeLive,
    unsubscribeLive,
    resetCloudLoop,
  } from "./lib/stores/live";
  import { errorDialog, dismissError, showError } from "./lib/stores/error_dialog";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { auth, hydrateAuth } from "./lib/stores/auth";
  import { probeSelfHostedServer } from "./lib/stores/serverReach";
  import { signOutEverything } from "./lib/stores/session";
  import {
    eyeOpen,
    langOpen,
    notifOpen,
    setLiveActivityShown,
    tourShown,
    updatePromptOpen,
  } from "./lib/stores/panels";
  import { navPopup } from "./lib/actions/spatialNav";
  import { offerUndo } from "./lib/actions/navUndo";
  import Modal from "./lib/components/Modal.svelte";
  import DeviceLimit from "./console/setup/DeviceLimit.svelte";
  import ManualSignInModal from "./lib/components/ManualSignInModal.svelte";
  
  
  
  import DebugPanel from "./lib/components/DebugPanel.svelte";
  import {
    DEBUG_TOOLS,
    debugDeviceLimit,
    debugPanelOpen,
    debugTourRequest,
    debugWelcomeRequest,
    restoreSurfaces,
    restoreStage,
    restoreType,
  } from "./lib/stores/debug";
  import Button from "./lib/components/Button.svelte";
  import {
    cloud,
    hydrateCloud,
    initCloudDeepLink,
    initCloudSessionWatch,
    manualSignIn,
    refreshCloud,
    exportAllCloudData,
  } from "./lib/stores/cloud";
  import {
    liberateOpen,
    closeLiberate,
  } from "./lib/stores/liberate";
  import LiberateStorageModal from "./lib/components/LiberateStorageModal.svelte";
  import { planEvent, dismissPlanEvent } from "./lib/stores/planEvents";
  import ProThanksModal from "./lib/components/ProThanksModal.svelte";
  import ProFarewellModal from "./lib/components/ProFarewellModal.svelte";
  import { initAutomaticListener } from "./lib/stores/automatic";
  import { followArt } from "./lib/stores/covers";
  import { customNames } from "./lib/stores/gameNames";
  import { prettifySlug } from "./lib/utils/format";
  import { toastError, toastInfo, toastSuccess } from "./lib/stores/toasts";
  import { backUpEverything, followTrayBackup } from "./lib/stores/trayBackup";
  import type { BackupAllItem } from "./lib/api";
  import { track } from "./lib/stores/telemetry";
  import { changePrefs, prefs, hydratePrefs } from "./lib/stores/prefs";
  import { initHotkey, overGame } from "./lib/stores/hotkey";
  import { hydratePins } from "./lib/stores/pins.svelte";
  import {
    hydrateLiveActivityLayout,
    liveActivityLayout,
  } from "./lib/stores/liveActivityLayout.svelte";
  import * as api from "./lib/api";
  import {
    checkForUpdates,
    lastReport,
    startUpdatePoller,
    type UpdateReport,
  } from "./lib/stores/updates";

  /**
   * Routing layout
   * --------------
   * The first steps (`/onboarding/*`) and the console (`/collection`, …) both
   * own the entire viewport; auth state decides which URL we land on at boot.
   */
  // svelte-spa-router routes. The catch-all is handled in `onMount`: we
  // hydrate auth, then `replace()` to the appropriate destination, so we
  // don't need a `*` route here.
  // One wrapper for every console route: the router mounts a route's component
  // afresh whenever the wrapper changes, and a wrapper per route took the whole
  // console down and up again on every change of section (the art faded in
  // from black, the floating panels were drawn anew).
  const consoleRoute = lazy(loadConsole);
  const routes = {
    "/onboarding/language": lazy(loadLanguage),
    "/onboarding/age": lazy(loadAge),
    "/onboarding/steam": lazy(loadSteam),
    "/onboarding/choose": lazy(loadChooseMode),
    "/onboarding/terms": lazy(loadTerms),
    "/onboarding/server": lazy(loadServerSetup),
    "/onboarding/token": lazy(loadTokenSetup),
    "/onboarding/done": lazy(loadOnboardingDone),
    "/collection": consoleRoute,
    "/preferences": consoleRoute,
    "/stats": consoleRoute,
    "/plans": consoleRoute,
    // Every state a game can show, for design work. Dev builds only: the build
    // turns `import.meta.env.DEV` into `false` and drops the route.
    ...(import.meta.env.DEV ? { "/states": consoleRoute } : {}),
  };

  let booted = $state(false);

  // Boot lands on its route with `replace`. After a webview reload the hash is
  // already there, and a same-location `replace` still reassigns the router's
  // location object. svelte-spa-router 5.1.1 cancels a lazy route's load when
  // that happens mid-load, then takes its loading placeholder for the loaded
  // component: the page sat on the spinner for good, with no error anywhere.
  // Only navigate when it actually moves, and wait for the move: the pages are
  // drawn once `booted` is set, and a page loaded on Settings (F5) was drawn
  // there and moved to the list mid-load, which ended on the same spinner.
  async function landOn(path: string) {
    if (router.location !== path) await replace(path);
  }

  // Ticking clock (1s) for the Eye panel's elapsed-time counter, only while
  // the panel is actually open.
  let now = $state(Date.now());
  $effect(() => {
    if (!$eyeOpen) return;
    now = Date.now();
    const id = setInterval(() => {
      if (!document.hidden) now = Date.now();
    }, 1000);
    return () => clearInterval(id);
  });

  // Guided app tour. Opens after onboarding whenever the *identity* you signed
  // in as differs from the one the tour was last shown for, so switching
  // accounts or self-hosting a different server replays it, while an ordinary
  // relaunch of the same session stays quiet. forget/logout/delete clear the
  // stored identity (see `clearTourSeen`), so reconnecting shows it again too.
  let showTour = $state(false);
  let tourAt = $state(0);
  $effect(() => tourShown.set(showTour));
  let lastSigChecked: string | null = null;
  const tourSig = $derived(
    $auth.user
      ? `self:${$auth.user.server_url}#${$auth.user.user_id}`
      : $cloud.account
        ? `cloud:${$cloud.account.user_id}`
        : null,
  );
  $effect(() => {
    const sig = tourSig;
    const loc = router.location;
    if (!booted || !sig || sig === lastSigChecked) return;
    // The tour is post-onboarding: it must not start while the wizard is still on
    // screen (the session exists from the `token` step, but the mode still has to be
    // picked in `done`). It waits for `finish()` to navigate to an app route; since
    // it depends on `router.location`, this effect re-evaluates after that
    // navigation.
    if (loc.startsWith("/onboarding")) return;
    lastSigChecked = sig;
    void loadTourSeen().then((seen) => {
      if (seen !== sig) {
        tourAt = 0;
        showTour = true;
      } else void openWelcome();
    });
  });
  // Consumed on sight: a dev reload remounts this component with the store
  // still set, and the tour would open again on its own.
  $effect(() => {
    if ($debugTourRequest > 0) {
      tourAt = 0;
      showTour = true;
      debugTourRequest.set(0);
    }
  });
  async function finishTour() {
    showTour = false;
    if (tourSig) await markTourSeen(tourSig);
  }
  /** B skipped it all from one step: for a moment it can be taken back there. */
  function skipTour(step: number) {
    void finishTour();
    offerUndo(() => {
      tourAt = step;
      showTour = true;
    });
  }

  // What 2.0 brings, once per machine. Never on the start that shows the tour: somebody
  // new gets the tour then and this the next time, not one window after the other.
  let welcome = $state<WelcomePage[]>([]);
  let welcomeAt = $state(0);
  let welcomeAsked = $state(false);
  async function openWelcome() {
    if (!$prefs) await hydratePrefs();
    const cloudUser = !!$cloud.account;
    const at = welcomeStart({
      seen: await loadWelcomeSeen(),
      cloud: cloudUser,
      told: $prefs?.ai_notice_seen ?? false,
    });
    if (at === null) return;
    welcomeAsked = false;
    welcomeAt = at;
    welcome = welcomePages(cloudUser);
  }
  function closeWelcome(told: boolean) {
    welcome = [];
    const toldBefore = $prefs?.ai_notice_seen ?? false;
    if (welcomeRead({ cloud: !!$cloud.account, told: told || toldBefore })) {
      markWelcomeSeen().catch((e) => console.warn("welcome not kept:", e));
    }
    if (told && !toldBefore) changePrefs(api.markAiNoticeSeen).catch((e) => console.warn("notice not kept:", e));
  }
  function dismissWelcome(told: boolean, at: number) {
    const pages = welcome;
    closeWelcome(told);
    offerUndo(() => {
      welcomeAt = at;
      welcome = pages;
    });
  }
  $effect(() => {
    if ($debugWelcomeRequest > 0) {
      welcomeAsked = false;
      welcomeAt = 0;
      welcome = welcomePages(true);
      debugWelcomeRequest.set(0);
    }
  });
  $effect(() => {
    if ($welcomeAgain > 0) {
      welcomeAsked = true;
      welcomeAt = 0;
      welcome = welcomePages(!!$cloud.account);
      welcomeAgain.set(0);
    }
  });

  // ---- tour
  // Each step can name a route to show behind it; the console's all live on
  // the Collection, so this only moves when the tour opened somewhere else.
  function tourNavigate(route: string | null) {
    if (route && router.location !== route) push(route);
  }

  // The update report is owned by `lastReport` in `stores/updates.ts`, both
  // the boot probe and the periodic re-check write to it. Reading via
  // `$lastReport` keeps this view in sync without a local mirror state.
  const updates = $derived<UpdateReport | null>($lastReport);

  // Long-running sessions need a periodic re-check; boot probe alone misses
  // releases shipped after the app was opened. The poller fires every 6h with
  // exponential backoff on failure (24h cap). Captured here so logout / unmount
  // can cancel it.
  let disposeUpdatePoller: (() => void) | null = null;
  let disposeTrayIntents: UnlistenFn[] = [];
  let disposeDebugKey: (() => void) | null = null;
  let deviceLimit = $state<{
    used: number;
    limit: number;
    plan: string;
  } | null>(null);
  let traySignOutOpen = $state(false);
  let traySigningOut = $state(false);

  onMount(async () => {
    // The window is born hidden (`"visible": false` in tauri.conf.json) so nobody
    // sees an empty rectangle while the webview starts. Ask for it as soon as the
    // DOM is up, *before* the hydrations: the window has to appear straight away,
    // not when the disk and the cloud answer.
    //
    // Not from `requestAnimationFrame`: a hidden window never repaints, so the
    // browser parks the callback and the call never leaves. The frontend was ready
    // and the window still sat there until the backend's 8-second deadline gave up
    // on it (`window.rs`), which is most of what "the app takes forever to open"
    // was. Showing before the first paint costs nothing here anyway, because the
    // window carries `backgroundColor` (`tauri.conf.json`): what appears in that
    // gap is the app's own background, not a white flash.
    // The backend has its own grace deadline; if the call fails the window
    // appears anyway. What it answers is whether the window was rebuilt after
    // being dropped in the tray (see `commands/window.rs`).
    const reopened = api.uiReady().catch(() => false);

    // Warms both possible startup destinations while the session hydrates: with a
    // session you end up on the console, without one on the wizard. By the time the
    // router asks for the chunk it is already cached, so splitting by route costs
    // the common path no wait. The other screens load when the user asks for
    // them.
    const warm = (load: () => Promise<unknown>) => void load().catch(() => {});
    warm(loadConsole);
    warm(loadLanguage);

    // Somebody opened the window, which the service checking in every day
    // (`active.day`, written by the server) cannot tell apart from a machine
    // left on. Kept once a day per machine.
    track("app.opened");

    // `is-<os>` on <html>, which the global stylesheet keys the font stack off.
    tagOs();
    void tagPaint();

    await Promise.all([hydrateAuth(), hydrateCloud()]);
    // A window rebuilt from the tray goes back to the page it was on; a fresh
    // start lands where it always did.
    // In development a `#/states` typed in the address bar is kept: it is the
    // page for looking at every state, and boot used to send it to the list.
    const asked = import.meta.env.DEV && router.location.startsWith("/states") ? router.location : null;
    const back = (await reopened) ? lastAppRoute() : asked;
    if ($auth.user) {
      await landOn(back ?? "/collection");
    } else if ($cloud.account) {
      // Cloud-only user (signed in via Gmail, no self-hosted server). Without
      // this branch they'd be dumped back into the onboarding wizard on every
      // launch because the old boot only checked `$auth.user`.
      await landOn(back ?? "/collection");
    } else {
      // No session at all → always start at the welcome screen. We used to
      // resume `routeForStep(loadStep())`, but a persisted "server" step (left
      // over from an old install or a session that was later logged out) trapped
      // the user straight on "Connect to your server" instead of showing the
      // welcome / chooser. The wizard re-hydrates the saved URL anyway, so
      // restarting from welcome loses nothing.
      await landOn("/onboarding/language");
    }
    booted = true;

    // Fire-and-forget reachability probe for a restored self-hosted session.
    // Non-blocking so a slow/dead server never holds up the UI; the banner
    // appears once the probe settles. Cloud-only users short-circuit inside.
    if ($auth.user) {
      void probeSelfHostedServer();
    }

    // Cloud OAuth callback handler: when the system browser hits
    // `hoard://auth/callback#access_token=…`, the Rust deep-link plugin
    // emits `deep-link://new-url`; we parse the fragment and call
    // `cloud_complete_login`. A sign-in started from the wizard ends on its
    // last step, where a self-hosted one ends too (sync mode, autostart);
    // from anywhere else it lands on Settings › Account, with the fresh plan
    // and usage.
    initCloudDeepLink(
      () => {
        if (router.location.startsWith("/onboarding")) push("/onboarding/done");
        else openSettings("account");
        toastSuccess($_("account.signin_success"));
      },
      (e) => {
        // The account is full and this machine is new to it. A dialog and not a
        // toast: the sign-in did not happen, and the user has to know why and
        // what the ways out are.
        const denial = api.deviceLimitDenial(e);
        if (denial) {
          deviceLimit = denial;
          return;
        }
        const msg = typeof e === "string" ? e : (e as Error).message;
        // The Rust side returns `i18n:<key>` for errors that should be shown
        // localized (e.g. the per-device free-account cap). Render the
        // translation on its own instead of wrapping it in "sign-in failed".
        if (msg.startsWith("i18n:")) {
          toastInfo($_(msg.slice(5)));
        } else {
          toastInfo($_("account.signin_failed", { values: { error: msg } }));
        }
      },
    );

    // Terminal cloud session expiry (Supabase revoked the refresh token, or the
    // device was unlinked). The Rust side already cleared the session, stopped
    // the pollers and held any self-hosted session stored alongside; here we calm
    // the cloud dot, tell the user and send them to the welcome screen. Which
    // account to sync next is theirs to pick, the app never switches on its own.
    initCloudSessionWatch(async () => {
      resetCloudLoop();
      toastInfo($_("account.session_expired"));
      await hydrateAuth();
      replace("/onboarding/language");
    });

    // The global shortcut that brings the app over a game (Alt+H out of the box).
    // Rust holds it, so it works with this window hidden or gone.
    initHotkey();

    // Register the Tauri listeners exactly once for the lifetime of this
    // app instance. Automatic mode's detect, track and sweep work runs entirely in
    // Rust now (`commands/automatic.rs`); these listeners just mirror its
    // `automatic-phase` / `automatic-scan-complete` events into the UI.
    // Idempotent, safe to call from any onMount path.
    initAutomaticListener();
    void followArt().catch(() => {});

    // Hydrate the global prefs store so the console's switches and any other
    // subscriber (Settings.svelte → `auto_restore`) paint with the correct
    // values the moment the boot blank lifts. `hydratePrefs` swallows its
    // own errors and falls back to pessimistic defaults.
    await hydratePrefs();
    await hydratePins();
    await hydrateLiveActivityLayout();

    // No startup scan kicked from here anymore: Rust's `restart_if_enabled`
    // (run during Tauri `setup()`) fires the first scan immediately when the
    // toggle was left on, and the work runs headless regardless of whether the
    // WebView is alive to catch the `automatic-phase` events. The listener
    // above will pick up phases mid-flight and the resulting tracked saves are
    // already in CliState by the time the user opens the Collection.

    // Subscribe to the live event firehose once. ActivityFeed
    // reads from the resulting stores; subscribing here (vs. in each
    // component's onMount) means a panel toggle doesn't tear down or
    // re-arm the listener and miss events in the gap.
    void subscribeLive();

    // Listen for server-pushed notifications (hoard://notification Tauri
    // event). No-op in browser dev, the listener just doesn't attach.
    void initServerNotifications();

    // Fire-and-forget update probe. The client-update check hits GitHub and
    // needs no session at all; the server half returns `null` when there's no
    // self-hosted server configured. Gating this on `$auth.user` meant a
    // user signed in only to Hoard Cloud (or fully signed out) never got the
    // desktop "update available" banner, they had to open Settings and run a
    // manual check. So we probe unconditionally and keep the poller running
    // for the whole session regardless of auth state.
    checkForUpdates().catch((e) =>
      console.warn("update check failed:", e),
    );
    disposeUpdatePoller = startUpdatePoller();

    // The tray menu's actions, sent by `tray.rs` as `tray://<intent>`. For
    // months its comments claimed the frontend handled them and nothing listened:
    // "Sign out" left the session in place, and "Back up everything now" and
    // "Settings…" only opened the window. Sign out asks first, because a tray
    // click is easy to make by accident.
    const onTrayIntent = (intent: string) => {
      switch (intent) {
        case "sign-out":
          traySignOutOpen = true;
          break;
        // Only when the tray could not do it without the window (see
        // `tray_backup_all`): an older service, none, or no saves.
        case "backup-all":
          void backUpEverything();
          break;
        case "open-settings":
          push("/preferences");
          break;
        // The shortcut, over a game: the console, with the way back offered.
        case "over-game":
          overGame.set(true);
          // Not out of the first steps, which have to finish first.
          if (!isConsoleRoute && !router.location.startsWith("/onboarding")) push("/collection");
          break;
      }
    };
    disposeTrayIntents = await Promise.all([
      ...["sign-out", "backup-all", "open-settings", "over-game"].map((intent) =>
        listen(`tray://${intent}`, () => onTrayIntent(intent)),
      ),
      // The tray backed everything up without opening this window; if it is open
      // anyway, it shows the failures.
      listen<BackupAllItem[]>("tray://backup-all-sent", (ev) => followTrayBackup(ev.payload)),
      listen<api.LaunchFailed>("launch://failed", ({ payload: { slug, reason, declined } }) => {
        const name = $customNames[slug] ?? prettifySlug(slug);
        if (declined) toastInfo($_("console.launch_declined", { values: { name } }));
        else toastError($_("console.launch_failed", { values: { name, reason } }));
      }),
    ]);
    // Sent while this window was being rebuilt, before the listeners existed.
    const waiting = await api.takeWindowIntent().catch(() => null);
    if (waiting) onTrayIntent(waiting);

    // Ctrl+Shift+D opens the dev console (dev and test builds only, see stores/debug.ts).
    if (DEBUG_TOOLS) {
      restoreSurfaces();
      restoreType();
      restoreStage();
      // `?debug` in the address opens the panel: in a browser, Ctrl+Shift+D
      // can belong to the browser before the page hears it.
      if (new URLSearchParams(window.location.search).has("debug")) debugPanelOpen.set(true);
      const onDebugKey = (e: KeyboardEvent) => {
        if (e.ctrlKey && e.shiftKey && (e.key === "D" || e.key === "d")) {
          e.preventDefault();
          debugPanelOpen.update((v) => !v);
        }
      };
      window.addEventListener("keydown", onDebugKey);
      disposeDebugKey = () => window.removeEventListener("keydown", onDebugKey);
    }
  });

  onDestroy(() => {
    disposeUpdatePoller?.();
    disposeUpdatePoller = null;
    for (const dispose of disposeTrayIntents) dispose();
    disposeTrayIntents = [];
    disposeDebugKey?.();
    disposeDebugKey = null;
    void unsubscribeLive();
  });

  async function confirmTraySignOut() {
    traySigningOut = true;
    try {
      await signOutEverything();
      traySignOutOpen = false;
      toastSuccess($_("dashboard.signed_out"));
      push("/onboarding/language");
    } catch (e) {
      showError(e);
    } finally {
      traySigningOut = false;
    }
  }

  /**
   * "Descargar saves" from the liberate dialog: kick off the account export
   * and send the user to Settings › Account, which owns the progress + download UI. The
   * dialog stays open, grabbing a copy first and *then* archiving is the whole
   * point of that button, so closing it would undo the user's train of thought.
   */
  async function handleLiberateDownload() {
    try {
      await exportAllCloudData();
      toastInfo($_("account.export_started"));
      openSettings("account");
    } catch (e) {
      showError(e);
    }
  }


  // The app's routes: all the console's, which owns the whole window with its
  // own top bar and hints. Everything that rides over the pages (the banners,
  // the plan dialogs, the page to come back to) shows only on these.
  const APP_ROUTE_PREFIXES = [
    "/collection",
    "/preferences",
    "/stats",
    "/plans",
    ...(import.meta.env.DEV ? ["/states"] : []),
  ];
  const isConsoleRoute = $derived(APP_ROUTE_PREFIXES.some((p) => router.location.startsWith(p)));
  // The console's top bar doubles as the title bar: `app.css` hides the old
  // strip and hangs the panels from the console's bar while this is set.
  // The first steps draw the same bar (`console/setup/SetupShell.svelte`).
  $effect(() => {
    document.documentElement.classList.toggle(
      "console-shell",
      isConsoleRoute || router.location.startsWith("/onboarding"),
    );
  });

  // The page the user is on, for a window that gets rebuilt after being dropped
  // in the tray (see `onMount`). App routes only: coming back into the middle of
  // the wizard would be a trap.
  const LAST_ROUTE_KEY = "hoard-last-route";
  $effect(() => {
    const loc = router.location;
    if (!booted || !APP_ROUTE_PREFIXES.some((p) => loc.startsWith(p))) return;
    try {
      localStorage.setItem(LAST_ROUTE_KEY, loc);
    } catch {
      /* best-effort */
    }
  });

  function lastAppRoute(): string | null {
    try {
      const loc = localStorage.getItem(LAST_ROUTE_KEY);
      return loc && APP_ROUTE_PREFIXES.some((p) => loc.startsWith(p)) ? loc : null;
    } catch {
      return null;
    }
  }

</script>

{#if !booted}
  <!--
    Tiny boot blank. We keep the markup minimal so users on slow disks don't
    see a flash of the welcome screen before the auth check completes.
  -->
  <div class="cx-boot" role="status" aria-label="Hoard">
    <div class="in"><b>Hoard</b><span class="bar"><i></i></span></div>
  </div>
{:else if isConsoleRoute}
  <div class="h-full">
    <Router {routes} />
  </div>
  {#if $eyeOpen}
    <div
      class="pinned-panel cx cx-hang fixed right-8 top-14 z-[61] w-[calc(var(--vu,1px)*340)]"
      transition:fly={{ y: -8, duration: 180 }}
      data-nav-hang
      use:navPopup={() => eyeOpen.set(false)}
    >
      <EyePanel {now} />
    </div>
  {/if}
  {#if $langOpen}
    <div
      class="pinned-panel cx cx-hang fixed right-8 top-14 z-[61] w-[calc(var(--vu,1px)*300)]"
      transition:fly={{ y: -8, duration: 180 }}
      data-nav-hang
      use:navPopup={() => langOpen.set(false)}
    >
      <LanguageMenu />
    </div>
  {/if}
  {#if $notifOpen}
    <NotificationsPanel />
  {/if}
{:else}
  <!-- The first steps render full-screen. -->
  <div class="h-full overflow-y-auto">
    <Router {routes} />
  </div>
{/if}

<UpdateConfirmModal
  open={$updatePromptOpen}
  report={updates}
  onClose={() => (updatePromptOpen.set(false))}
/>

<!-- Tray → "Sign out". The menu item only opens the window; the confirmation
     and the actual sign-out are here. -->
<Modal
  open={traySignOutOpen}
  title={$_("tray.sign_out_confirm_title")}
  dismissible={!traySigningOut}
  onClose={() => (traySignOutOpen = false)}
>
  <p>{$_("tray.sign_out_confirm_body")}</p>
  {#snippet footer()}
    <Button
      variant="secondary"
      disabled={traySigningOut}
      onclick={() => (traySignOutOpen = false)}
    >
      {$_("common.cancel")}
    </Button>
    <Button
      variant="danger"
      loading={traySigningOut}
      onclick={confirmTraySignOut}
    >
      {$_("dashboard.sign_out")}
    </Button>
  {/snippet}
</Modal>

<DeviceLimit
  open={deviceLimit !== null || $debugDeviceLimit !== null}
  used={deviceLimit?.used ?? $debugDeviceLimit?.used ?? 0}
  limit={deviceLimit?.limit ?? $debugDeviceLimit?.limit ?? 0}
  plan={deviceLimit?.plan ?? $debugDeviceLimit?.plan ?? "free"}
  onClose={() => {
    deviceLimit = null;
    debugDeviceLimit.set(null);
  }}
/>

<ManualSignInModal
  url={$manualSignIn?.url ?? null}
  failed={$manualSignIn?.failed ?? false}
  detail={$manualSignIn?.detail ?? null}
  onClose={() => manualSignIn.set(null)}
/>

{#if DEBUG_TOOLS}
  <DebugPanel />
{/if}

<ErrorDialog error={$errorDialog} onClose={dismissError} />

<!-- Always mounted above everything else: asks the service where an update
     stands and covers the screen when nothing underneath can usefully run
     (expired deadline, install in progress, or a window left behind by a
     restarted service). -->
<UpdateGate />

<!-- "Liberar espacio" lives at the shell level, not inside Account: it's needed
     the moment an upload bounces off a full account, and that happens while the
     user is on the Collection or nowhere at all. -->
<LiberateStorageModal
  open={$liberateOpen}
  onClose={closeLiberate}
  onDownload={handleLiberateDownload}
  onDone={() => void refreshCloud()}
/>

<!-- Los dos diálogos de plan: el agradecimiento al pagar Pro y la despedida al
     cancelarlo. Cada uno se ve UNA vez (el marcador vive en disco, por cuenta:
     `stores/planEvents.ts`) y en mitad de la aplicación, porque lo que los
     dispara pasa fuera (en el navegador, en Polar) y aquí sólo llega en el
     siguiente `/v1/me`. Sólo sobre las rutas de la aplicación: en mitad del
     asistente de alta no hay dónde volver, y con la cuenta congelada por
     borrado manda su pantalla. -->
{#if isConsoleRoute && !$cloud.account?.deleted_at}
  <ProThanksModal open={$planEvent === "thanks"} onClose={dismissPlanEvent} />
  <ProFarewellModal open={$planEvent === "farewell"} onClose={dismissPlanEvent} />
  <!-- After whatever else is up, and never over a game. -->
  {#if welcome.length > 0 && !showTour && !$overGame && $planEvent === null}
    <Welcome pages={welcome} startAt={welcomeAt} asked={welcomeAsked} onClose={closeWelcome} onBack={dismissWelcome} />
  {/if}
{/if}

<!-- Bottom-right stack. The storage banner rides above the activity panel and
     survives it being closed: a full account is the one state that has to stay
     on screen, since nothing gets backed up until it clears. A docked panel
     the user widened takes the stack with it. It sits on the Sync and
     Automatic panel while that one is in its corner (`--cx-dock-room`). -->
{#if isConsoleRoute}
  {@const panel = liveActivityLayout()}
  <div
    data-nav-hint-avoid
    class="pointer-events-none fixed right-4 z-40 flex w-[min(22rem,calc(100vw-2rem))] flex-col items-stretch gap-2"
    style:bottom="calc(1rem + var(--cx-dock-room, 0px))"
    style:width={panel.docked && panel.width !== null
      ? `min(${panel.width}px, calc(100vw - 2rem))`
      : undefined}
  >
    <StorageFullBanner />
    <PassReminderBanner />
    {#if $prefs?.live_activity_visible ?? true}
      <ActivityFeed onClose={() => void setLiveActivityShown(false)} />
    {/if}
  </div>
{/if}

<Toaster />
<ScaleBadge />

<!-- Account scheduled for deletion: a blocking screen over everything (incl. the
     tour). The account is frozen server-side, so the app behind is dead until
     the user reactivates or signs out. -->
{#if $cloud.hydrated && $cloud.account?.deleted_at}
  <AccountDeletedModal />
{:else if showTour}
  <TourOverlay startAt={tourAt} onClose={finishTour} onSkip={skipTour} navigate={tourNavigate} />
{/if}
