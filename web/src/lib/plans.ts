import type { PlanId, PlanLimits } from './types';

const GB = 1024 * 1024 * 1024;
const MB = 1024 * 1024;

/**
 * Plan limits for the landing/pricing/account UI. Must match the server's
 * `crates/hoard-server/src/cloud/plans.rs` 1:1, when one changes, the
 * other has to follow in the same release. Two tiers post-1.6.1; Pro+ was
 * dropped.
 */
export const PLANS: Record<PlanId, PlanLimits> = {
  free: {
    id: 'free',
    storageBytes: 2 * GB,
    devices: 3,
    saves: null,
    versionHistoryForever: true,
    maxSaveSizeBytes: 1 * GB,
    maxSaveSizeCeilingBytes: 1536 * MB,
    bandwidthQuotaBytes: 5 * GB,
    bandwidthWindowSecs: 15 * 60,
    priceMonthly: 0,
    priceYearly: 0,
    priceOnce: 0
  },
  pro: {
    id: 'pro',
    // Pro x1 base tier. Higher tiers (+25 GB steps) only change storageBytes,
    // never the plan; sold via storage stepper -> server resolves the product.
    storageBytes: 100 * GB,
    devices: null,
    saves: null,
    versionHistoryForever: true,
    maxSaveSizeBytes: 10 * GB,
    maxSaveSizeCeilingBytes: 10 * GB,
    bandwidthQuotaBytes: 15 * GB,
    bandwidthWindowSecs: 15 * 60,
    priceMonthly: 1.99,
    // Yearly = monthly × 10 (two months free).
    priceYearly: 19.99,
    // The one-year pass costs the same as a year of subscription: what it
    // sells is not a discount but a card that is never charged again.
    priceOnce: 19.99
  }
};

export const PLAN_ORDER: PlanId[] = ['free', 'pro'];

/** A size in the page's language: French counts in octets ("2 Go"), and the
 *  decimal mark follows the language too. Without one it reads in English. */
function size(value: number, unit: 'B' | 'KB' | 'MB' | 'GB', digits = 0, lang?: string | null): string {
  const text = value.toLocaleString(lang || 'en', {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
    useGrouping: false
  });
  return `${text} ${lang?.startsWith('fr') ? unit.replace('KB', 'ko').replace('B', 'o') : unit}`;
}

function wholeSize(bytes: number, lang?: string | null): string {
  return bytes >= GB ? size(bytes / GB, 'GB', 0, lang) : size(bytes / MB, 'MB', 0, lang);
}

export function formatBytes(bytes: number, lang?: string | null): string {
  if (bytes < 1024) return size(bytes, 'B', 0, lang);
  if (bytes < MB) return size(bytes / 1024, 'KB', 1, lang);
  if (bytes < GB) return size(bytes / MB, 'MB', 1, lang);
  return size(bytes / GB, 'GB', 1, lang);
}

export function formatPlanQuota(plan: PlanId, lang?: string | null): string {
  return wholeSize(PLANS[plan].storageBytes, lang);
}

/** "1 GB" / "10 GB", used in plan-card feature list. */
export function formatMaxSaveSize(plan: PlanId, lang?: string | null): string {
  return wholeSize(PLANS[plan].maxSaveSizeBytes, lang);
}

/** The cap's default and how far the user can push it: "1 GB" when the plan
 *  has no room above the default, "1 GB (up to 1.5 GB)" when it does. */
export function formatMaxSaveSizeRange(plan: PlanId, lang?: string | null): string {
  const p = PLANS[plan];
  if (p.maxSaveSizeCeilingBytes <= p.maxSaveSizeBytes) return formatMaxSaveSize(plan, lang);
  const ceiling = p.maxSaveSizeCeilingBytes / GB;
  const top = size(ceiling, 'GB', Number.isInteger(ceiling) ? 0 : 1, lang);
  return `${formatMaxSaveSize(plan, lang)} \u2013 ${top}`;
}

/** "5 GB" / "15 GB", used in plan-card feature list. */
export function formatBandwidthQuota(plan: PlanId, lang?: string | null): string {
  return wholeSize(PLANS[plan].bandwidthQuotaBytes, lang);
}

export function usagePercent(used: number, plan: PlanId): number {
  const limit = PLANS[plan].storageBytes;
  if (limit === 0) return 0;
  return Math.min(100, Math.round((used / limit) * 100));
}

export function daysUntil(iso: string | null): number | null {
  if (!iso) return null;
  const target = new Date(iso).getTime();
  const now = Date.now();
  const ms = target - now;
  if (ms < 0) return 0;
  return Math.ceil(ms / (1000 * 60 * 60 * 24));
}
