/**
 * What the user says about a version: pinned at the top (with a place),
 * secured, named. The list on screen changes at once and the server follows,
 * so the same reordering lives in both (`reorder_top`, hoard-core).
 */
import type { SnapshotEntry, VersionMarks } from "../../lib/api";

/** The pinned ones, in their order. */
export function topOf(list: SnapshotEntry[]): SnapshotEntry[] {
  return list
    .filter((v) => v.pin_order != null && !v.deleted_at)
    .sort((a, b) => a.pin_order! - b.pin_order! || b.version_num - a.version_num);
}

/** The list as it is after `marks` land on `version`. */
export function withMarks(list: SnapshotEntry[], version: number, marks: VersionMarks): SnapshotEntry[] {
  let places: Map<number, number> | null = null;
  if (marks.pin_order !== undefined) {
    const top = topOf(list)
      .map((v) => v.version_num)
      .filter((n) => n !== version);
    if (marks.pin_order > 0) top.splice(marks.pin_order - 1, 0, version);
    places = new Map(top.map((n, i) => [n, i + 1]));
  }
  return list.map((v) => {
    const own = v.version_num === version;
    return {
      ...v,
      is_pinned: own && marks.is_pinned !== undefined ? marks.is_pinned : v.is_pinned,
      name: own && marks.name !== undefined ? marks.name.trim() || null : v.name,
      pin_order: places ? (places.get(v.version_num) ?? null) : v.pin_order,
    };
  });
}
