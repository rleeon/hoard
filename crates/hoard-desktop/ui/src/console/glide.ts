/** The lit piece of a segmented control (`.cx-seg`), moved to the chosen
 *  segment: the child whose `aria-selected`, `aria-pressed` or `aria-checked`
 *  is true. The piece is the track's `::before`, placed with two variables, so
 *  sliding it is one compositor-friendly box and the segments never repaint
 *  their own fill. The first place is taken without the slide. */
export function glide(node: HTMLElement): { destroy: () => void } {
  const CHOSEN = ':scope > :is([aria-selected="true"], [aria-pressed="true"], [aria-checked="true"])';
  const sizes = new ResizeObserver(() => place());

  function place() {
    const on = node.querySelector<HTMLElement>(CHOSEN);
    if (!on) {
      node.classList.remove("glides");
      return;
    }
    node.style.setProperty("--seg-x", `${on.offsetLeft}px`);
    node.style.setProperty("--seg-w", `${on.offsetWidth}px`);
    if (!node.classList.contains("glides")) {
      node.classList.add("glides", "still");
      requestAnimationFrame(() => node.classList.remove("still"));
    }
  }

  function watch() {
    sizes.disconnect();
    sizes.observe(node);
    for (const child of node.children) sizes.observe(child);
  }

  const changes = new MutationObserver((records) => {
    if (records.some((r) => r.type === "childList")) watch();
    place();
  });
  changes.observe(node, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["aria-selected", "aria-pressed", "aria-checked"],
  });
  watch();
  place();
  return {
    destroy() {
      changes.disconnect();
      sizes.disconnect();
    },
  };
}
