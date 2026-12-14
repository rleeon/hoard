/**
 * A game's folders are numbered slots: 1 is the saved games, from 2 up anything
 * else (config, mods), synced the same way. The number is what pairs a folder
 * here with the same folder on another machine, so it is the user's to pick
 * once a game has more than one: auto-numbering gave the same folder 2 on
 * Windows and 3 on Linux, and the two never synced with each other.
 */
import type { TrackedSave } from "../api";

/** One slot as offered when adding a folder. `here` has a folder on this
 *  machine; `cloud` exists in the cloud from another machine and nothing here;
 *  `free` is an unused number. */
export type SlotOption = {
  n: number;
  kind: "here" | "cloud" | "free";
  /** The folder holding the slot here, for `here`. */
  path?: string;
  /** The cloud row to join, for `cloud`. */
  orphan?: TrackedSave;
};

/** The slots of one game, `rows` being every row of its slug (this machine's
 *  and the cloud's), up to the first number past the highest used. It counts the
 *  cloud's rows too: if the folder is 2 on the other machine, it has to be able
 *  to be 2 here, or the two never see each other. */
export function slotMap(rows: TrackedSave[]): SlotOption[] {
  const numbered = rows.filter((t) => t.slot !== null);
  const top = numbered.reduce((m, t) => Math.max(m, t.slot as number), 0);
  const out: SlotOption[] = [];
  for (let n = 1; n <= top + 1; n += 1) {
    const here = numbered.find((t) => t.slot === n && !t.orphan && t.local_path);
    if (here) {
      out.push({ n, kind: "here", path: here.local_path });
      continue;
    }
    const cloud = numbered.find((t) => t.slot === n);
    out.push(cloud ? { n, kind: "cloud", orphan: cloud } : { n, kind: "free" });
  }
  return out;
}

/** The lowest number nobody uses, here or in the cloud: what is proposed for a
 *  folder that really is new. */
export function nextFreeSlot(rows: TrackedSave[]): number {
  const opts = slotMap(rows);
  return (opts.find((o) => o.kind === "free") ?? opts[opts.length - 1]).n;
}

/** Whether a folder added now needs the number asked: only once some slot is
 *  taken, here or in the cloud. The first folder is slot 1 with no question. */
export function asksForSlot(rows: TrackedSave[]): boolean {
  return slotMap(rows).some((o) => o.kind !== "free");
}
