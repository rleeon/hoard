/** Moves the element's content to a box at the end of `<body>`. The console
 *  sits in a size container, and a size container is the box that
 *  `position: fixed` measures from: a dialog left inside it would cover a
 *  slice of the page instead of the window.
 *
 *  The element itself stays where Svelte put it, empty. Svelte removes a block
 *  by walking the siblings from its first node to its last, and when the last
 *  one had been moved away the walk never met it and went on through whatever
 *  followed: leaving Settings › Versions, whose last node was its dialog's box,
 *  took the anchors of every other section with it and Settings stayed empty
 *  until it was opened again (Dec 2026). Only in a release build: the dev
 *  server wraps each component in a node of its own, which hid it. */
export function portal(node: HTMLElement): { destroy: () => void } {
  const host = document.createElement("div");
  host.append(...node.childNodes);
  document.body.appendChild(host);
  return { destroy: () => host.remove() };
}
