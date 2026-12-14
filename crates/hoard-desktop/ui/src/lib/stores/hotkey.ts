/**
 * The shortcut that brings Hoard over a game, full screen, and sends it back:
 * whether it is on and which combination.
 *
 * It lives in `localStorage`, like the theme and the accent: it is *this*
 * machine's preference and has no reason to travel to the service's
 * `prefs.json`. The keys are the ones the in-game HUD used, so a combination
 * picked for it carries over.
 *
 * The shortcut itself is registered by Rust (`hotkey_bind`), not from this page:
 * the page belongs to the main window, and on Linux that window is dropped while
 * it sits hidden in the tray, which is exactly when the shortcut is needed.
 */
import { invoke } from "@tauri-apps/api/core";
import { get, writable } from "svelte/store";

const KEY_ENABLED = "hoard-overlay-enabled";
const KEY_HOTKEY = "hoard-overlay-hotkey";

/** Alt+H, the h for Hoard. */
export const DEFAULT_HOTKEY = "Alt+H";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function keep(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* best-effort */
  }
}

// On out of the box: it is what makes the app reachable with a full-screen game
// in front.
export const hotkeyEnabled = writable<boolean>(read(KEY_ENABLED) !== "0");
export const hotkeyAccel = writable<string>(read(KEY_HOTKEY) || DEFAULT_HOTKEY);

/** Registers the shortcut when it is on and releases it when it is not. */
async function apply(): Promise<void> {
  const accel = get(hotkeyEnabled) ? get(hotkeyAccel) : null;
  try {
    await invoke("hotkey_bind", { accel });
  } catch (e) {
    // The common case: another application already took that combination. Not
    // fatal, since another can be picked in Settings.
    console.warn(`couldn't register "${accel}" as Hoard's shortcut:`, e);
  }
}

export function setHotkeyEnabled(on: boolean): void {
  hotkeyEnabled.set(on);
  keep(KEY_ENABLED, on ? "1" : "0");
  void apply();
}

export function setHotkeyAccel(accel: string): void {
  hotkeyAccel.set(accel);
  keep(KEY_HOTKEY, accel);
  void apply();
}

/** The shortcut brought the window over a game: the console offers the way
 *  back. Cleared when the window is hidden again. */
export const overGame = writable(false);

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) overGame.set(false);
  });
}

/** Back to the game: what pressing the shortcut again does. */
export function backToGame(): void {
  overGame.set(false);
  void invoke("hotkey_toggle").catch(() => {});
}

export function initHotkey(): void {
  void apply();
}
