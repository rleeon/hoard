import { describe, expect, it } from "vitest";
import type { SnapshotEntry } from "../../lib/api";
import { topOf, withMarks } from "./marks";

const v = (version_num: number, pin_order: number | null = null): SnapshotEntry => ({
  version_num,
  file_count: 1,
  total_size_bytes: 1,
  is_pinned: false,
  pin_order,
  name: null,
  keeper: false,
  device_name: null,
  created_at: "2026-12-21T10:00:00Z",
  deleted_at: null,
  insight: null,
});
const top = (list: SnapshotEntry[]) => topOf(list).map((x) => x.version_num);

describe("marks on versions", () => {
  it("makes room for a version that takes a place", () => {
    const list = [v(9), v(7, 1), v(3, 2)];
    expect(top(withMarks(list, 9, { pin_order: 1 }))).toEqual([9, 7, 3]);
    expect(top(withMarks(list, 3, { pin_order: 1 }))).toEqual([3, 7]);
    expect(top(withMarks(list, 9, { pin_order: 999 }))).toEqual([7, 3, 9]);
    expect(top(withMarks(list, 7, { pin_order: 0 }))).toEqual([3]);
  });

  it("closes the gap a cleanup left", () => {
    const out = withMarks([v(9), v(7, 1), v(3, 4)], 9, { pin_order: 999 });
    expect(topOf(out).map((x) => x.pin_order)).toEqual([1, 2, 3]);
  });

  it("changes only what it is told to", () => {
    const [a] = withMarks([v(9, 1)], 9, { is_pinned: true });
    expect(a).toMatchObject({ is_pinned: true, pin_order: 1, name: null });
    const [b] = withMarks([{ ...v(9), name: "Boss" }], 9, { name: "  " });
    expect(b.name).toBeNull();
  });
});
