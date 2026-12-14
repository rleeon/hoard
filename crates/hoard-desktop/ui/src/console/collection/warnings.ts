/**
 * What the last scan has to say about folders already tracked: a backup mirror
 * tracked instead of the save, symbolic links the backup does not follow, a
 * folder that is an install, an installer or a Wine prefix, and a whole game
 * folder whose saves are still being learnt. Read from the cached detection
 * report, which carries them for every tracked save (`run_scan`).
 *
 * "Not now" lasts the session (`stores/dismissedWarnings.svelte.ts`).
 */
import type { DetectionReport, FolderWarning, LearnWarning, LinkWarning, MirrorWarning } from "../../lib/api";
import { isDismissed } from "../../lib/stores/dismissedWarnings.svelte";

export type SaveWarnings = {
  mirror: MirrorWarning | null;
  link: LinkWarning | null;
  folder: FolderWarning | null;
  learn: LearnWarning | null;
};

export type Warnings = {
  mirror: MirrorWarning[];
  links: LinkWarning[];
  folders: FolderWarning[];
  learn: LearnWarning[];
};

export const NO_WARNINGS: Warnings = { mirror: [], links: [], folders: [], learn: [] };

export function warningsOf(report: DetectionReport | null): Warnings {
  if (!report) return NO_WARNINGS;
  return {
    mirror: report.mirror_warnings ?? [],
    links: report.link_warnings ?? [],
    folders: report.folder_warnings ?? [],
    learn: report.learn_warnings ?? [],
  };
}

/** The warnings of one save that were not put off for the session. */
export function forSave(w: Warnings, saveId: string): SaveWarnings {
  const pick = <T extends { save_id: string }>(list: T[], kind: Parameters<typeof isDismissed>[0]) =>
    list.find((x) => x.save_id === saveId && !isDismissed(kind, saveId)) ?? null;
  return {
    mirror: pick(w.mirror, "mirror"),
    link: pick(w.links, "links"),
    folder: pick(w.folders, "folders"),
    learn: pick(w.learn, "learn"),
  };
}

export function hasAny(s: SaveWarnings): boolean {
  return !!(s.mirror || s.link || s.folder || s.learn);
}
