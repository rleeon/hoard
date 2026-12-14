/**
 * A small panel the user drags anywhere over the console: the controller
 * hints and the Sync and Automatic switches. Each remembers where it was left
 * across restarts and every screen, kept beside the window corner it was left
 * nearest to, so a window that grows or shrinks keeps it there instead of
 * stranding it in the middle.
 *
 * Whenever it cannot tell where to go, it goes home: a spot that cannot be
 * read, or one the window is too small for now. The spot is kept, not
 * overwritten, so the window made big again brings the panel back to it. A
 * double click sends it home for good.
 */

export type Spot = { ax: "left" | "right"; ay: "top" | "bottom"; x: number; y: number };

function valid(v: unknown): v is Spot {
  if (!v || typeof v !== "object") return false;
  const s = v as Record<string, unknown>;
  return (
    (s.ax === "left" || s.ax === "right") &&
    (s.ay === "top" || s.ay === "bottom") &&
    typeof s.x === "number" &&
    typeof s.y === "number" &&
    Number.isFinite(s.x) &&
    Number.isFinite(s.y) &&
    s.x >= 0 &&
    s.y >= 0
  );
}

export class Floating {
  spot = $state<Spot>(null as never);
  /** Where it is while being dragged, from the window's top-left corner. */
  dragging = $state<{ left: number; top: number } | null>(null);
  w = $state(0);
  h = $state(0);
  vw = $state(window.innerWidth);
  vh = $state(window.innerHeight);

  readonly home: Spot;
  private readonly key: string;

  constructor(key: string, home: Spot) {
    this.key = key;
    this.home = home;
    let start = home;
    try {
      const v = JSON.parse(localStorage.getItem(key) ?? "null");
      if (valid(v)) start = v;
    } catch {
      /* home, then */
    }
    this.spot = start;
  }

  /** Where it is drawn now: the user's spot while the window has room for
   *  it, home otherwise. */
  get shown(): Spot {
    const { spot } = this;
    return spot.x <= this.vw - this.w && spot.y <= this.vh - this.h ? spot : this.home;
  }

  get atHome(): boolean {
    const s = this.shown;
    const { home } = this;
    return !this.dragging && s.ax === home.ax && s.ay === home.ay && s.x === home.x && s.y === home.y;
  }

  // Home too is kept inside a window smaller than the panel and its margin.
  private clampX = (x: number) => Math.max(0, Math.min(x, this.vw - this.w));
  private clampY = (y: number) => Math.max(0, Math.min(y, this.vh - this.h));

  get style(): string {
    const d = this.dragging;
    if (d) return `left:${this.clampX(d.left)}px;top:${this.clampY(d.top)}px`;
    const { ax, ay, x, y } = this.shown;
    return `${ax}:${this.clampX(x)}px;${ay}:${this.clampY(y)}px`;
  }

  resized = () => {
    this.vw = window.innerWidth;
    this.vh = window.innerHeight;
  };

  goHome = () => this.store(this.home);

  /** Pointer down on the panel: it follows the pointer until let go. Not on
   *  its buttons, which stay buttons. */
  grab = (e: PointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest("button")) return;
    // No text selection and no focus change for a drag: held down and moved,
    // the press would otherwise select whatever text it passes over, screens
    // hidden behind the art included. WebKit can still start a selection from
    // the mouse press that follows the pointer one, so that is refused too.
    e.preventDefault();
    window.getSelection()?.removeAllRanges();
    const noSelect = (ev: Event) => ev.preventDefault();
    document.addEventListener("selectstart", noSelect);
    document.documentElement.classList.add("cx-dragging");
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const dx = e.clientX - r.left;
    const dy = e.clientY - r.top;
    this.dragging = { left: r.left, top: r.top };
    const move = (ev: PointerEvent) => {
      this.dragging = { left: ev.clientX - dx, top: ev.clientY - dy };
    };
    const drop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", drop);
      document.removeEventListener("selectstart", noSelect);
      document.documentElement.classList.remove("cx-dragging");
      window.getSelection()?.removeAllRanges();
      const d = this.dragging;
      if (!d) return;
      const left = this.clampX(d.left);
      const top = this.clampY(d.top);
      const ax = left + this.w / 2 < this.vw / 2 ? "left" : "right";
      const ay = top + this.h / 2 < this.vh / 2 ? "top" : "bottom";
      this.dragging = null;
      this.store({
        ax,
        ay,
        x: Math.round(ax === "left" ? left : this.vw - left - this.w),
        y: Math.round(ay === "top" ? top : this.vh - top - this.h),
      });
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", drop);
  };

  private store(next: Spot) {
    this.spot = valid(next) ? next : this.home;
    try {
      localStorage.setItem(this.key, JSON.stringify(this.spot));
    } catch {
      /* best-effort */
    }
  }
}
