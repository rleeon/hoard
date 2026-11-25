/**
 * `bind:clientWidth` + `bind:clientHeight` as an action that can be left off.
 *
 * A cover measures its frame to ask for art of the right size. Most frames are
 * a fixed `h-12 w-12`, and measuring those cost an observed element, a callback
 * on mount and two state writes per cover for an answer the caller already had.
 * Pass `null` and the element is not observed at all. One observer serves every
 * element, as with Svelte's own size bindings.
 */

type OnSize = (width: number, height: number) => void;

const listeners = new WeakMap<Element, OnSize>();
let observer: ResizeObserver | null = null;

function shared(): ResizeObserver {
  observer ??= new ResizeObserver((entries) => {
    for (const { target } of entries) {
      const el = target as HTMLElement;
      listeners.get(el)?.(el.clientWidth, el.clientHeight);
    }
  });
  return observer;
}

export function boxSize(node: HTMLElement, onSize: OnSize | null) {
  let current: OnSize | null = null;
  const watch = (next: OnSize | null) => {
    if (next === current) return;
    if (current) {
      listeners.delete(node);
      shared().unobserve(node);
    }
    current = next;
    if (next) {
      listeners.set(node, next);
      shared().observe(node);
    }
  };
  watch(onSize);
  return {
    update: watch,
    destroy: () => watch(null),
  };
}
