/** Plays the console's entrance on a block each time `key` changes, without
 *  rebuilding what is inside it. Settings keeps one component mounted across
 *  Sync, Detection and Versions, and a `{#key}` would rebuild it on every move.
 *  The two classes run the same keyframes under two names: swapping the name is
 *  what makes the browser start it again. Nothing plays on the first mount. */
export function enter(node: HTMLElement, key: unknown): { update: (next: unknown) => void } {
  let flip = false;
  return {
    update(next) {
      if (next === key) return;
      key = next;
      flip = !flip;
      node.classList.toggle("cx-in-a", flip);
      node.classList.toggle("cx-in-b", !flip);
    },
  };
}
