/**
 * Detected games hidden until the next scan. Hiding one for good goes
 * through the service's ignore list (`ignoreDetectedGame`); this is the
 * lighter choice, kept in memory and dropped when a scan is asked for or the
 * app starts again.
 */
import { writable } from "svelte/store";

export const hiddenForNow = writable<ReadonlySet<string>>(new Set());

export function hideForNow(slug: string): void {
  hiddenForNow.update((s) => new Set(s).add(slug));
}

export function showHiddenAgain(): void {
  hiddenForNow.set(new Set());
}
