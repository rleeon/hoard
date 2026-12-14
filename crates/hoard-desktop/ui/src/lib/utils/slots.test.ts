import { describe, expect, it } from "vitest";
import type { TrackedSave } from "../api";
import { asksForSlot, nextFreeSlot, slotMap } from "./slots";

function row(slot: number | null, over: Partial<TrackedSave> = {}): TrackedSave {
  return {
    save_id: `s${slot}${over.orphan ? "-o" : ""}`,
    game_slug: "hades",
    label: "main",
    name: null,
    slot,
    local_path: `/saves/${slot}`,
    cloud_version_num: 3,
    local_version_num: 3,
    last_backup_at: null,
    paused: false,
    total_size_bytes: 1000,
    orphan: false,
    local_size_bytes: 800,
    preset: null,
    allow_device_local: null,
    ...over,
  };
}

describe("slots", () => {
  it("asks nothing for a game's first folder", () => {
    expect(asksForSlot([])).toBe(false);
    expect(slotMap([])).toEqual([{ n: 1, kind: "free" }]);
  });

  it("tells a folder here from one waiting in the cloud, and offers one past the top", () => {
    const opts = slotMap([row(1), row(3, { orphan: true, local_path: "" })]);
    expect(opts.map((o) => [o.n, o.kind])).toEqual([
      [1, "here"],
      [2, "free"],
      [3, "cloud"],
      [4, "free"],
    ]);
    expect(opts[2].orphan?.save_id).toBe("s3-o");
  });

  it("proposes the lowest number nobody uses", () => {
    expect(nextFreeSlot([row(1), row(3, { orphan: true, local_path: "" })])).toBe(2);
    expect(nextFreeSlot([row(1), row(2)])).toBe(3);
  });

  it("leaves rows from before slots existed out of the numbering", () => {
    expect(slotMap([row(null)])).toEqual([{ n: 1, kind: "free" }]);
  });
});
