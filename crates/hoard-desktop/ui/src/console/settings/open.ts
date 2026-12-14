/**
 * Opening Settings on a given section from anywhere: the end of a sign-in, the
 * export started from the storage dialog. The section is kept where Settings
 * reads it when it mounts, and announced for when it is already on screen.
 */
import { push } from "svelte-spa-router";
import { writable } from "svelte/store";
import type { SectionId } from "./tree";

export const SECTION_KEY = "hoard-console-section";

/** A section asked for while Settings may already be open. Settings takes it
 *  and clears it. */
export const wantedSection = writable<SectionId | null>(null);

export function openSettings(id: SectionId): void {
  try {
    localStorage.setItem(SECTION_KEY, id);
  } catch {
    /* best-effort: Settings still gets `wantedSection` */
  }
  wantedSection.set(id);
  void push("/preferences");
}
