/**
 * Switches that move the moment they are pressed and stay where they were sent.
 *
 * A switch shows what the user last asked for until the real value says the
 * same and nothing is still on its way. Pressed again while a write is out,
 * the new wish does not race it: it waits and goes after it, so the writes
 * land in the order they were asked for and only the last one decides. Each
 * write sets a value, it never toggles one, so a stale copy of the page cannot
 * send the opposite of what is on screen.
 *
 * Every switch had its own version of this, and each got one part wrong: a
 * timer of an earlier press letting go of a later one, a second press dropped
 * while the first was out, a reload painting the old value back. The switch
 * went on, off and on again (Dec 2026).
 *
 *   const sw = new Intent();
 *   <button
 *     aria-checked={sw.shown(key, real)}
 *     use:sw.follow={[key, real]}
 *     onclick={() => sw.press(key, real, (v) => save(v))}
 *   >
 *
 * `write` reports its own failure (a toast) and throws: the switch then goes
 * back. It resolves once the page holds a value read after it: a write that
 * leaves the reload to happen on its own let the switch go on a value read
 * before it, and a reload from between two presses then painted the opposite
 * (Dec 2026). A write that succeeds but never shows up in the real value lets
 * go after four seconds.
 */
import { tick, untrack } from "svelte";

const GIVE_UP_MS = 4000;

export class Intent {
  #want = $state<Record<string, boolean>>({});
  #sending = new Set<string>();
  #queued = new Map<string, boolean>();
  #real = new Map<string, boolean>();
  #timers = new Map<string, ReturnType<typeof setTimeout>>();

  /** What the switch shows: the wish while there is one, else the real value. */
  shown(key: string, real: boolean): boolean {
    return this.#want[key] ?? real;
  }

  /** Whether `key` still has a wish of its own on screen. */
  moving(key: string): boolean {
    return key in this.#want;
  }

  /** Pressed: flips what the switch shows and sends that value. */
  press(key: string, real: boolean, write: (value: boolean) => Promise<unknown>): void {
    const value = !(this.#want[key] ?? real);
    this.#want[key] = value;
    this.#stopTimer(key);
    if (!this.#real.has(key)) this.#real.set(key, real);
    if (this.#sending.has(key)) this.#queued.set(key, value);
    else void this.#send(key, value, write);
  }

  /** The real value, as the page last read it. */
  seen(key: string, real: boolean): void {
    this.#real.set(key, real);
    this.#settle(key);
  }

  /** `use:intent.follow={[key, real]}`: tells the intent each value the page
   *  reads, so the switch lets go the moment the real one agrees. */
  follow = (_node: HTMLElement, [key, real]: [string, boolean]) => {
    untrack(() => this.seen(key, real));
    return {
      update: ([k, r]: [string, boolean]) => untrack(() => this.seen(k, r)),
    };
  };

  async #send(key: string, value: boolean, write: (value: boolean) => Promise<unknown>): Promise<void> {
    this.#sending.add(key);
    try {
      await write(value);
    } catch {
      // Refused: back to what is really there, and whatever was waiting
      // behind it goes too, since it was asked of a switch that never moved.
      this.#sending.delete(key);
      this.#queued.delete(key);
      this.#drop(key);
      return;
    }
    const after = this.#queued.get(key);
    this.#queued.delete(key);
    if (after !== undefined && after !== value) {
      this.#sending.delete(key);
      return this.#send(key, after, write);
    }
    // The page draws what the write read back before anything compares it.
    await tick();
    this.#sending.delete(key);
    if (this.#queued.has(key)) {
      // Pressed again while that settled: its value goes now.
      const next = this.#queued.get(key)!;
      this.#queued.delete(key);
      if (next !== value) return this.#send(key, next, write);
    }
    if (!this.#settle(key)) {
      this.#timers.set(
        key,
        setTimeout(() => this.#drop(key), GIVE_UP_MS),
      );
    }
  }

  #settle(key: string): boolean {
    if (!(key in this.#want) || this.#sending.has(key) || this.#queued.has(key)) return false;
    if (this.#real.get(key) !== this.#want[key]) return false;
    this.#drop(key);
    return true;
  }

  #drop(key: string): void {
    this.#stopTimer(key);
    delete this.#want[key];
  }

  #stopTimer(key: string): void {
    const t = this.#timers.get(key);
    if (t !== undefined) clearTimeout(t);
    this.#timers.delete(key);
  }
}
