import { callable } from "@decky/api";
import type {
  AccountSummary,
  ApiResult,
  CatalogInfo,
  DetectedGame,
  DetectionReport,
  DeviceInfo,
  DeviceLoginStart,
  IgnoredGame,
  LibrarySave,
  SaveFinding,
  SnapshotEntry,
  SpaceReport,
  State,
  SwitchName,
  SyncPrefs,
  UpdateState,
  VersionCaps,
} from "./types";

export const refresh = callable<[], State>("refresh");
export const syncNow = callable<[], string>("sync_now");
export const backupSave = callable<[saveId: string], ApiResult>("backup_save");
export const listLibrary = callable<
  [],
  ApiResult & { saves?: LibrarySave[]; findings?: SaveFinding[]; server_ok?: boolean }
>("list_library");
export const setSavePaused = callable<[saveId: string, paused: boolean], ApiResult>(
  "set_save_paused",
);
export const setSaveBackupOnClose = callable<
  [saveId: string, mode: "default" | "saving" | "closing"],
  ApiResult
>("set_save_backup_on_close");
export const setSaveLocalPath = callable<[saveId: string, path: string], ApiResult>(
  "set_save_local_path",
);
export const untrackSave = callable<[saveId: string], ApiResult>("untrack_save");
export const listSnapshots = callable<
  [saveId: string, includeDeleted?: boolean],
  ApiResult & { snapshots?: SnapshotEntry[] }
>("list_snapshots");
export const restoreSave = callable<
  [saveId: string, versionNum?: number | null, backupFirst?: boolean],
  ApiResult & {
    version_num?: number;
    files_extracted?: number;
    bytes_extracted?: number;
    safety_version?: number | null;
  }
>("restore_save");
export const restartEngine = callable<[], ApiResult>("restart_engine");
export const startServiceNow = callable<[], ApiResult>("start_service_now");
export const setSwitch = callable<[name: SwitchName, enabled: boolean], string>("set_switch");
export const getSyncPrefs = callable<[], ApiResult & { prefs?: SyncPrefs }>("get_sync_prefs");
export const setSyncPref = callable<
  [field: string, value: string | number | boolean],
  ApiResult & { prefs?: SyncPrefs }
>("set_sync_pref");
export const scanGames = callable<[deep: boolean], ApiResult & { report?: DetectionReport }>(
  "scan_games",
);
export const cachedDetection = callable<[], ApiResult & { report?: DetectionReport | null }>(
  "cached_detection",
);
export const trackDetected = callable<
  [gameSlug: string, localPath: string, displayName?: string | null, steamAppId?: number | null],
  ApiResult & { save?: LibrarySave }
>("track_detected");
export const adoptSave = callable<
  [saveId: string, gameSlug: string, label: string, localPath: string],
  ApiResult & { save?: LibrarySave }
>("adopt_save");
export const listIgnored = callable<[], ApiResult & { games?: IgnoredGame[] }>("list_ignored");
export const setIgnored = callable<[slug: string, ignored: boolean], ApiResult>("set_ignored");
export const getCatalogStatus = callable<[], ApiResult & { catalog?: CatalogInfo }>(
  "get_catalog_status",
);
export const refreshCatalog = callable<[], ApiResult & { catalog?: CatalogInfo }>(
  "refresh_catalog",
);
export const getUpdateStatus = callable<[], ApiResult & { update?: UpdateState }>(
  "get_update_status",
);
export const applyUpdate = callable<[version?: string | null], ApiResult & { update?: UpdateState }>(
  "apply_update",
);
export const snoozeUpdate = callable<[hours?: number], ApiResult & { update?: UpdateState }>(
  "snooze_update",
);
export const signOut = callable<[], ApiResult>("sign_out");
export const getAccountSummary = callable<[], ApiResult & { summary?: AccountSummary }>(
  "get_account_summary",
);
export const deviceLoginStart = callable<[], ApiResult & Partial<DeviceLoginStart>>(
  "device_login_start",
);
export const deviceLoginPoll = callable<
  [deviceCode: string],
  ApiResult & { status?: "pending" | "approved" | "denied" | "expired" }
>("device_login_poll");
export const listDevices = callable<[], ApiResult & { devices?: DeviceInfo[] }>("list_devices");
export const getLocalSpace = callable<[], ApiResult & { report?: SpaceReport }>("get_local_space");
export const clearConflicts = callable<
  [saveId?: string | null],
  ApiResult & { freed_bytes?: number }
>("clear_conflicts");
export const getVersionCaps = callable<[], ApiResult & Partial<VersionCaps>>("get_version_caps");
export const previewMaxVersions = callable<
  [maxVersions: number, manual?: boolean],
  ApiResult & { would_delete?: number }
>("preview_max_versions");
export const setMaxVersions = callable<
  [maxVersions: number | null, manual?: boolean],
  ApiResult
>("set_max_versions");

// Keep DetectedGame referenced cleanly for external consumers.
export type _DetectedGameRef = DetectedGame;

export function ago(at: string | null | undefined): string {
  if (!at) return "";
  const parsed = Date.parse(at);
  if (Number.isNaN(parsed)) return "";
  const secs = Math.max(0, (Date.now() - parsed) / 1000);
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)} min ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)} h ago`;
  return `${Math.floor(secs / 86400)} d ago`;
}

export function agoEpoch(epochSecs: number | null | undefined): string {
  if (!epochSecs) return "bundled";
  const secs = Math.max(0, Math.floor(Date.now() / 1000) - epochSecs);
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)} min ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)} h ago`;
  return `${Math.floor(secs / 86400)} d ago`;
}

export function host(server: string): string {
  return server.replace(/^https?:\/\//, "").replace(/\/$/, "");
}

export function formatBytes(n: number): string {
  let val = Math.max(0, n);
  const units = ["B", "KB", "MB", "GB"];
  for (const unit of units) {
    if (val < 1024 || unit === "GB") {
      return unit === "B" ? `${Math.round(val)} ${unit}` : `${val.toFixed(1)} ${unit}`;
    }
    val /= 1024;
  }
  return `${val.toFixed(1)} GB`;
}

export function tailPath(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts.length > 2 ? `.../${parts.slice(-2).join("/")}` : path;
}

export function updatePhaseName(update: UpdateState | null | undefined): string {
  if (!update) return "unknown";
  return typeof update.phase === "string" ? update.phase : update.phase?.phase || "unknown";
}
