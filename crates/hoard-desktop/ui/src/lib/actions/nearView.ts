/**
 * Tells an element whether it is on screen or close to it.
 *
 * A cover off screen is an empty box: no request for its art, and no decoded
 * image held for it. "Close" is one screen of its scroller above and below,
 * so by the time a cover scrolls in, or the arrows reach it, it is already
 * drawn.
 *
 * The observer's root has to be that scroller, not the window. The pages
 * scroll inside `<main>`, and a margin on the window does not reach past the
 * box `<main>` clips to: the next row down would only start loading once it
 * was already in view. One observer per scroller serves every cover in it.
 */

type OnNear = (near: boolean) => void;

const listeners = new WeakMap<Element, OnNear>();
const observers = new WeakMap<Element, IntersectionObserver>();
let windowObserver: IntersectionObserver | null = null;

function scrollerOf(node: HTMLElement): HTMLElement | null {
  for (let el = node.parentElement; el; el = el.parentElement) {
    const y = getComputedStyle(el).overflowY;
    if (y === "auto" || y === "scroll") return el;
  }
  return null;
}

function observerFor(root: HTMLElement | null): IntersectionObserver {
  const make = () =>
    new IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting } of entries) {
          listeners.get(target)?.(isIntersecting);
        }
      },
      { root, rootMargin: "100% 0px" },
    );
  if (!root) return (windowObserver ??= make());
  let io = observers.get(root);
  if (!io) {
    io = make();
    observers.set(root, io);
  }
  return io;
}

export function nearView(node: HTMLElement, onNear: OnNear) {
  const io = observerFor(scrollerOf(node));
  listeners.set(node, onNear);
  io.observe(node);
  return {
    update(next: OnNear) {
      listeners.set(node, next);
    },
    destroy() {
      listeners.delete(node);
      io.unobserve(node);
    },
  };
}
