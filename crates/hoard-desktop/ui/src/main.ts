// The browser preview (`?mock`, development only) has to answer the very first
// invoke, so it goes in before anything that might make one.
import "./console/dev/mock";
// i18n must be imported first so registrations and `init()` happen before any
// component subscribes to `$_`. The module has top-level side effects.
import { i18nReady } from "./lib/i18n";
import { initAccent } from "./lib/stores/theme";
import { initUiScale, initUiScaleShortcuts } from "./lib/stores/uiScale";
import { tagOs } from "./lib/os";
import { installHoverAnim } from "./lib/actions/hoverAnim";
import { installSpatialNav } from "./lib/actions/spatialNav";
import { installKnobs } from "./lib/actions/knob";
import { installLiquid } from "./lib/actions/liquid";
import { installTooltips } from "./lib/actions/tooltip";
import { installGamepad } from "./lib/actions/gamepad";
import { installKeyboard } from "./lib/stores/keyboard";
import { initPerfSwitches } from "./lib/stores/perf";
import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";

// Paint the stored accent before mount so the first frame already wears the
// chosen gem instead of flashing emerald first. Pure DOM, no i18n, so it is
// safe to run synchronously here.
initAccent();
initPerfSwitches();
installHoverAnim();
// Ctrl+wheel and Ctrl +/-/0. Wiring two listeners costs nothing and belongs
// here rather than in the awaited scale below, where the shortcuts would sit
// dead until the locale dictionary finished loading.
initUiScaleShortcuts();
installSpatialNav();
installTooltips();
installLiquid();
installKnobs();
installGamepad();
installKeyboard();

// The engine's own menu is a browser's: Back, and a Reload that throws away
// what is open. A field keeps it, and so does selected text, for copying.
if (!import.meta.env.DEV) {
  window.addEventListener("contextmenu", (e) => {
    const field = e.target instanceof Element && e.target.closest("input, textarea, [contenteditable]");
    if (!field && !getSelection()?.toString()) e.preventDefault();
  });
}

// Wait for svelte-i18n to finish loading the active locale's dictionary
// before mounting. If we mount eagerly, the first render hits `$_(...)`
// while no messages are loaded, svelte-i18n throws, and Svelte unwinds,
// leaving the user with a blank, body-coloured window. (See v1.2.1 bug.)
//
// It is the *only* thing that blocks the mount: loading an already-registered
// dictionary. The language preference stored on disk runs in parallel and has its
// own deadline inside `i18nReady`; see the i18n module.
/** Paints our own title bar when the window has no system one.
 *
 * Rust decides and Rust answers (`titlebar.rs`), which is what keeps this
 * honest: it reports the bar the window ended up wearing, so a failure on that
 * side, the switch in Settings, gamescope and macOS all end the same way, with
 * the system bar and nothing mounted here. The window's own `isDecorated` only
 * knows about the decoration, and a bar the user asked to keep is not the same
 * question. */
async function mountTitlebar(): Promise<void> {
  try {
    const { windowTitlebar } = await import("./lib/api");
    if (!(await windowTitlebar()).own) return;
    const { default: Titlebar } = await import(
      "./lib/components/Titlebar.svelte"
    );
    document.documentElement.classList.add("has-titlebar");
    mount(Titlebar, { target: document.body });
  } catch {
    /* No Tauri (browser dev) or the call failed: the system bar stays. */
  }
}

async function bootstrap() {
  await i18nReady;
  // Interface scale is the engine's own zoom, so it travels over IPC and
  // can't be applied synchronously the way the theme is. Awaiting it here costs
  // nothing visible, the main window is created with `visible: false` and Rust
  // only shows it once the app is up, and buys a first frame already at the
  // chosen size instead of one that snaps to it a moment later.
  await initUiScale();
  // The title bar's own markup keys off `is-windows`, so the class has to be on
  // <html> before it mounts rather than when `App` comes up.
  tagOs();
  await mountTitlebar();
  return mount(App, {
    target: document.getElementById("app")!,
  });
}

const app = bootstrap();

export default app;
