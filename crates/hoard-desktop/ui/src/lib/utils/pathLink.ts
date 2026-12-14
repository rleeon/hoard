/**
 * What a printed path does when pressed: it goes to the clipboard first, then
 * the file manager is asked to open it. The copy comes first so that a desktop
 * with no file manager, a path from another device or an opener that fails
 * still leaves the user with something to paste (asked that way, Dec 2026).
 */
import { get } from "svelte/store";
import { _ } from "svelte-i18n";
import { revealPath } from "../api";
import { toastError, toastInfo } from "../stores/toasts";

/** Whether `text` reads as a path on some system: rooted at `/`, at the home
 *  folder (`~`), at a drive (`C:\`, `D:/`) or a network share (`\\host`).
 *  A Flatpak's app id or a `steam://` link is printed in the same places and is
 *  not one. */
export function isSystemPath(text: string | null | undefined): text is string {
  const t = text?.trim() ?? "";
  return /^(\/|~(?:[/\\]|$)|[A-Za-z]:[\\/]|\\\\[^\\])/.test(t);
}

/** The clipboard, without trusting it: the async API can be refused (no focus,
 *  a webview without the permission), so the old selection copy stays as the
 *  second try. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    /* falls through to the selection copy */
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.cssText = "position:fixed;top:0;left:0;opacity:0;pointer-events:none";
  const active = document.activeElement as HTMLElement | null;
  document.body.append(area);
  try {
    area.select();
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
    active?.focus({ preventScroll: true });
  }
}

/** Copy, then open. Resolves to whether it was copied; only says something
 *  when a step failed, since the open window is the answer otherwise. */
export async function copyAndReveal(path: string): Promise<boolean> {
  const copied = await copyText(path);
  let opened = true;
  try {
    await revealPath(path);
  } catch {
    opened = false;
  }
  const t = get(_);
  if (!copied && !opened) toastError(t("path.neither"));
  else if (!opened) toastInfo(t("path.copied_not_opened"));
  else if (!copied) toastInfo(t("path.opened_not_copied"));
  return copied;
}

/** `text` cut where any of `paths` appears, for a sentence that carries one:
 *  the pieces in order, each marked as a path or not. Longest first, so a
 *  folder and the file inside it both found in one line pick the file. */
export function splitPaths(text: string, paths: (string | null | undefined)[]): { text: string; path: boolean }[] {
  const wanted = [...new Set(paths.filter(isSystemPath))].sort((a, b) => b.length - a.length);
  const out: { text: string; path: boolean }[] = [];
  let rest = text;
  while (rest) {
    let at = -1;
    let hit = "";
    for (const p of wanted) {
      const i = rest.indexOf(p);
      if (i >= 0 && (at < 0 || i < at)) {
        at = i;
        hit = p;
      }
    }
    if (at < 0) {
      out.push({ text: rest, path: false });
      break;
    }
    if (at > 0) out.push({ text: rest.slice(0, at), path: false });
    out.push({ text: hit, path: true });
    rest = rest.slice(at + hit.length);
  }
  return out;
}
