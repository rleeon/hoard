export type Level = "ok" | "info" | "warn" | "error";

export interface Item {
  key: string;
  at: string;
  level: Level;
  title: string;
  body: string;
}

export interface Notice {
  title: string;
  body: string;
  level: Level;
}

export const SWITCHES = [
  ["backup_success", "Notify on successful backup"],
  ["backup_problems", "Notify on backup problems"],
  ["restore_success", "Notify when a save downloads from the cloud"],
  ["restore_problems", "Notify on download problems"],
  ["game_activity", "Notify when a game starts or stops"],
  ["updates", "Notify when an update needs you"],
] as const;

export type SwitchName = (typeof SWITCHES)[number][0];
export type Switches = Record<SwitchName, boolean>;

export interface Slot {
  save_id: string;
  name: string;
  path: string;
  running: boolean;
  armed: boolean;
}

export interface ScanNote {
  note: string;
  kind?: string;
  done?: number;
  total?: number;
  tracked?: number;
  stage?: string;
}

export interface State {
  connected: boolean;
  error: string;
  running: boolean;
  problem: string;
  engine_reason: string;
  is_cloud: boolean;
  daemon_version: string;
  server: string;
  watched: number;
  slots: Slot[];
  recent: Item[];
  // Null when the service is too old to keep them.
  switches: Switches | null;
  scan?: ScanNote | null;
}

export interface ApiResult {
  ok: boolean;
  code?: string;
  unsupported?: boolean;
  error?: string;
}

export interface SyncPrefs {
  mode: "manual" | "backup_only" | "full_sync";
  automatic_mode: boolean;
  backup_on_close: boolean;
  backup_wait_secs: number;
  conflict_retention_days: number;
}

export interface CatalogInfo {
  games: number;
  has_runtime_override: boolean;
  updated_at?: number | null;
  size_bytes?: number | null;
}

export interface UpdateState {
  current: string;
  latest?: string | null;
  staged?: string | null;
  phase: { phase: string; hold?: string } | string;
  mandatory?: boolean;
  unattended?: boolean;
  last_error?: string | null;
}

export interface DetectedGame {
  slug: string;
  display_name: string;
  found_paths: string[];
  steam_app_id?: number | null;
  install_dir?: string | null;
}

export interface DetectionReport {
  games: DetectedGame[];
}

export interface IgnoredGame {
  slug: string;
  display_name: string;
}

export interface AccountSummary {
  is_cloud: boolean;
  server_url: string;
  user_label: string;
  plan?: string | null;
  storage_used_bytes: number;
  storage_limit_bytes: number;
  storage_status: string;
  devices_used?: number | null;
  devices_limit?: number | null;
  saves_used?: number | null;
  saves_limit?: number | null;
  max_versions?: number | null;
  max_manual_versions?: number | null;
}

export interface DevicePlaying {
  slug: string;
  name: string;
  since?: string | null;
}

export interface DeviceInfo {
  id: string;
  device_name: string;
  os?: string | null;
  online: boolean;
  this_device: boolean;
  last_seen_at?: string | null;
  playing: DevicePlaying[];
}

export interface ConflictGroup {
  save_id: string;
  display_name: string;
  copies: number;
  bytes: number;
  newest?: string | null;
}

export interface SpaceReport {
  conflicts: ConflictGroup[];
  conflicts_bytes: number;
}

export interface DeviceLoginStart {
  device_code: string;
  user_code: string;
  verification_uri: string;
  verification_uri_complete?: string | null;
  interval_secs: number;
  expires_in_secs: number;
}

export interface VersionCaps {
  auto_max: number | null;
  manual_max: number | null;
}

export interface LibrarySave {
  save_id: string;
  game_slug: string;
  display_name: string;
  label: string;
  name?: string | null;
  slot?: number | null;
  local_path: string;
  cloud_version_num?: number | null;
  local_version_num?: number | null;
  last_backup_at?: string | null;
  paused: boolean;
  total_size_bytes: number;
  orphan: boolean;
  local_size_bytes?: number | null;
  backup_on_close?: boolean | null;
  running?: boolean;
  armed?: boolean;
}

export interface SaveFinding {
  save_id: string;
  game_slug: string;
  label: string;
  code: string;
  severity: "error" | "warning" | "notice";
  manual: boolean;
  path: string;
  detail: string;
  suggested_path?: string | null;
}

export interface SnapshotEntry {
  version_num: number;
  file_count: number;
  total_size_bytes: number;
  is_pinned: boolean;
  pin_order?: number | null;
  name?: string | null;
  keeper?: boolean;
  device_name?: string | null;
  created_at: string;
  deleted_at?: string | null;
  insight?: { t?: string; c?: number; r?: number; d?: number; n?: number } | null;
}

export type Route =
  | { view: "home" }
  | { view: "games" }
  | { view: "game"; saveId: string }
  | { view: "versions"; saveId: string; title: string; localVersion: number | null }
  | { view: "detect" }
  | { view: "settings" }
  | { view: "system" }
  | { view: "login" }
  | { view: "recent" };
