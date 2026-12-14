import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Intent } from "./intent.svelte";

// A write the test settles by hand, in any order it likes.
function writes() {
  const sent: { value: boolean; ok: () => void; fail: () => void }[] = [];
  const write = (value: boolean) =>
    new Promise<void>((resolve, reject) => {
      sent.push({ value, ok: resolve, fail: () => reject(new Error("no")) });
    });
  return { sent, write };
}
// Lets the settled writes run on: microtasks only, the timers are fake.
const tick = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
};

describe("Intent", () => {
  beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] }));
  afterEach(() => vi.useRealTimers());

  it("moves at once and stays through a stale read", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write);
    expect(sw.shown("k", false)).toBe(true);
    // A reload that left before the write: still the old value.
    sw.seen("k", false);
    expect(sw.shown("k", false)).toBe(true);
    sent[0].ok();
    await tick();
    expect(sw.shown("k", false)).toBe(true);
    // The real value catches up: the wish goes, nothing on screen moves.
    sw.seen("k", true);
    expect(sw.moving("k")).toBe(false);
    expect(sw.shown("k", true)).toBe(true);
  });

  it("queues a second press behind the first and sends only what is new", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write); // on
    sw.press("k", false, write); // off, while on is out
    expect(sw.shown("k", false)).toBe(false);
    expect(sent.map((s) => s.value)).toEqual([true]);
    // A read taken between the two still says off: nothing lets go yet.
    sw.seen("k", false);
    expect(sw.moving("k")).toBe(true);
    sent[0].ok();
    await tick();
    expect(sent.map((s) => s.value)).toEqual([true, false]);
    // The read after the first write says on: the switch stays off.
    sw.seen("k", true);
    expect(sw.shown("k", true)).toBe(false);
    sent[1].ok();
    await tick();
    sw.seen("k", false);
    expect(sw.moving("k")).toBe(false);
  });

  it("on, off, on while the first is out sends one write", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write);
    sw.press("k", false, write);
    sw.press("k", false, write);
    expect(sw.shown("k", false)).toBe(true);
    sent[0].ok();
    await tick();
    expect(sent.length).toBe(1);
  });

  it("goes back when the write is refused", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write);
    sent[0].fail();
    await tick();
    expect(sw.moving("k")).toBe(false);
    expect(sw.shown("k", false)).toBe(false);
  });

  it("lets go after a while when the real value never agrees", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write);
    sent[0].ok();
    await tick();
    expect(sw.moving("k")).toBe(true);
    vi.advanceTimersByTime(4000);
    expect(sw.moving("k")).toBe(false);
  });

  it("a later press is not let go by an earlier press's timer", async () => {
    const sw = new Intent();
    const { sent, write } = writes();
    sw.seen("k", false);
    sw.press("k", false, write);
    sent[0].ok();
    await tick();
    vi.advanceTimersByTime(3000);
    sw.press("k", false, write); // back off, 3 s into the first one's wait
    vi.advanceTimersByTime(1500);
    expect(sw.shown("k", false)).toBe(false);
    expect(sw.moving("k")).toBe(true);
  });
});
