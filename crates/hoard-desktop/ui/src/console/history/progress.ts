import { get } from "svelte/store";
import { _ } from "svelte-i18n";
import type { RestoreProgress } from "../../lib/api";
import { formatBytes } from "../../lib/utils/format";

/** What a restore or an export is doing, in words. */
export function progressLabel(p: RestoreProgress): string {
  const t = get(_);
  const values = { downloaded: formatBytes(p.downloaded), total: formatBytes(p.total) };
  if (p.phase === "pre_backup") {
    return p.total > 0
      ? t("history.progress_pre_backup", { values })
      : t("history.progress_pre_backup_indeterminate");
  }
  if (p.phase === "downloading") {
    return p.total > 0
      ? t("history.progress_downloading", { values })
      : t("history.progress_downloading_indeterminate");
  }
  return t("history.progress_done");
}

/** `null` while the size is not known: the bar runs without a measure. */
export function progressPercent(p: RestoreProgress): number | null {
  if (p.total <= 0) return null;
  return Math.min(100, Math.round((p.downloaded / p.total) * 100));
}
