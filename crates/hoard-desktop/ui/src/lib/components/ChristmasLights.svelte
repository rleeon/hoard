<script lang="ts">
  /**
   * Christmas's garland: a string of coloured bulbs hanging from the pine title
   * bar, scalloped between clips along its gold edge, with a few icicles in
   * between. The bulbs come up and go down slowly, each on its own clock, so
   * the string always has some lit and never flashes all at once.
   *
   * Like the pumpkins, nothing repeats and it is rolled afresh every time it
   * goes up: loops of different lengths and sag, one or two bulbs on each, every
   * bulb with its own colour (never the same as its neighbour's) and angle.
   * Over the menu the loops stay shallow so the first item's label is clear.
   *
   * A bulb the pointer brushes, or presses, blows: a flash, the light goes
   * out, a few bits of glass drop, and a few seconds later it flickers back.
   * That is hit-tested from the window's own pointer events rather than by
   * giving the bulbs the pointer, so a bulb hanging over a button never steals
   * its click.
   *
   * Web Animations, not CSS, for the same reason as everything else seasonal:
   * reduced motion flattens CSS animations to nothing.
   */
  import { onMount } from "svelte";

  type Bulb = { x: number; y: number; tilt: number; hue: number; chroma: number };
  type Icicle = { x: number; len: number; w: number; drips: boolean };

  const WIRE = "oklch(0.46 0.07 150)";
  const MENU_EDGE = 260;
  /** Red, orange, gold, green and blue: the old-fashioned string. */
  const HUES = [
    { hue: 27, chroma: 0.2 },
    { hue: 55, chroma: 0.17 },
    { hue: 90, chroma: 0.15 },
    { hue: 150, chroma: 0.16 },
    { hue: 250, chroma: 0.16 },
  ];

  const GARLAND = (() => {
    const r = Math.random;
    const between = (a: number, b: number) => a + r() * (b - a);
    const pins: number[] = [];
    const loops: string[] = [];
    const bulbs: Bulb[] = [];
    const icicles: Icicle[] = [];
    let last = -1;
    let x = -between(10, 50);
    while (x < 4200) {
      const span = between(70, 130);
      const sag = x < MENU_EDGE ? between(2, 3.5) : between(3, 6.5);
      const cx = x + span * between(0.35, 0.65);
      loops.push(`M${x.toFixed(1)} 0Q${cx.toFixed(1)} ${(sag * 2).toFixed(1)} ${(x + span).toFixed(1)} 0`);
      pins.push(x);
      const ts = r() < 0.65 ? [between(0.35, 0.65)] : [between(0.22, 0.4), between(0.6, 0.78)];
      for (const t of ts) {
        const px = (1 - t) ** 2 * x + 2 * (1 - t) * t * cx + t ** 2 * (x + span);
        const py = 2 * (1 - t) * t * sag * 2;
        let pick = Math.floor(r() * HUES.length);
        if (pick === last) pick = (pick + 1 + Math.floor(r() * (HUES.length - 1))) % HUES.length;
        last = pick;
        // A bulb hangs off the wire at whatever angle it was clipped on.
        bulbs.push({ x: px, y: py, tilt: between(-32, 32), ...HUES[pick] });
      }
      if (r() < 0.3) {
        const at = x + span * between(0.15, 0.85);
        const n = 1 + Math.floor(r() * 3);
        for (let i = 0; i < n; i++) {
          icicles.push({
            x: at + i * between(2.6, 4),
            len: i === 0 ? between(6, 12) : between(3, 8),
            w: between(1.2, 1.9),
            drips: i === 0 && r() < 0.5,
          });
        }
      }
      x += span;
    }
    return { pins, loops, bulbs, icicles };
  })();

  let width = $state(window.innerWidth);
  const loops = $derived(GARLAND.loops.filter((_, i) => GARLAND.pins[i] <= width));
  const pins = $derived(GARLAND.pins.filter((p) => p <= width + 2));
  const bulbs = $derived(GARLAND.bulbs.filter((b) => b.x <= width + 12));
  const icicles = $derived(GARLAND.icicles.filter((c) => c.x <= width + 4));

  const BULB = "M0 2.2C-2.3 2.6-2.7 6.4-1.6 8.5-1 9.7 1 9.7 1.6 8.5 2.7 6.4 2.3 2.6 0 2.2Z";
  /** From the clip to the middle of the glass, scale included. */
  const GLASS = 6.7;
  const NS = "http://www.w3.org/2000/svg";

  let svg: SVGSVGElement | undefined = $state();

  onMount(() => {
    let running: Animation[] = [];
    const moving = new WeakSet<Element>();
    let dripTimer: ReturnType<typeof setTimeout> | undefined;

    function start() {
      running = running.filter((a) => (a.effect as KeyframeEffect | null)?.target?.isConnected);
      if (!svg) return;
      for (const el of svg.querySelectorAll<SVGGElement>("[data-glow]")) {
        if (moving.has(el)) continue;
        moving.add(el);
        // Never fully dark: an unlit bulb still has its colour, it only loses
        // the light inside it.
        const a = el.animate(
          [
            { opacity: 0.18, offset: 0 },
            { opacity: 1, offset: 0.3 },
            { opacity: 1, offset: 0.55 },
            { opacity: 0.18, offset: 0.85 },
            { opacity: 0.18, offset: 1 },
          ],
          { duration: 6000 + Math.random() * 7000, iterations: Infinity, easing: "ease-in-out" },
        );
        a.currentTime = Math.random() * 13000;
        running.push(a);
      }
      for (const el of svg.querySelectorAll<SVGGElement>("[data-sway]")) {
        if (moving.has(el)) continue;
        moving.add(el);
        const swing = 1 + Math.random() * 2;
        const a = el.animate(
          [{ transform: `rotate(${-swing}deg)` }, { transform: `rotate(${swing}deg)` }],
          { duration: 2600 + Math.random() * 2400, iterations: Infinity, direction: "alternate", easing: "ease-in-out" },
        );
        a.currentTime = Math.random() * 4000;
        running.push(a);
      }
    }

    /** Now and then one icicle lets a drop go. */
    function drip() {
      dripTimer = setTimeout(() => {
        if (!document.hidden && svg) {
          const drops = [...svg.querySelectorAll<SVGCircleElement>("[data-drop]")];
          const d = drops[Math.floor(Math.random() * drops.length)];
          d?.animate(
            [
              { transform: "translateY(0) scale(0.4)", opacity: 0 },
              { transform: "translateY(0) scale(1)", opacity: 0.9, offset: 0.45 },
              { transform: "translateY(26px) scale(1, 1.3)", opacity: 0 },
            ],
            { duration: 1700, easing: "cubic-bezier(.55,0,.9,.6)" },
          );
        }
        drip();
      }, 4000 + Math.random() * 9000);
    }

    const blown = new Set<number>();
    const relights = new Set<ReturnType<typeof setTimeout>>();

    function blow(i: number) {
      if (blown.has(i) || !svg) return;
      const bulb = svg.querySelector<SVGGElement>(`[data-bulb="${i}"]`);
      const b = bulbs[i];
      if (!bulb || !b) return;
      blown.add(i);
      const lit = [...bulb.querySelectorAll<SVGGElement>("[data-lit]")];
      const out = lit.map((el) =>
        el.animate([{ opacity: 1 }, { opacity: 1, offset: 0.25 }, { opacity: 0 }], {
          duration: 260,
          fill: "forwards",
          easing: "ease-out",
        }),
      );
      bulb.querySelector("[data-flash]")?.animate(
        [
          { transform: "scale(0.5)", opacity: 0 },
          { transform: "scale(1.2)", opacity: 0.95, offset: 0.3 },
          { transform: "scale(1.8)", opacity: 0 },
        ],
        { duration: 300, easing: "ease-out" },
      );
      // The glass falls straight down whatever angle the bulb hangs at, so the
      // bits go on the unrotated group, starting where the glass is.
      const t = (b.tilt * Math.PI) / 180;
      const cx = -GLASS * Math.sin(t);
      const cy = GLASS * Math.cos(t);
      for (let k = 0; k < 3; k++) {
        // The animation's transform would replace a `transform` attribute on
        // the bit itself, so the starting point goes on a group around it.
        const at = document.createElementNS(NS, "g");
        at.setAttribute("transform", `translate(${(cx + (k - 1) * 1.4).toFixed(1)} ${cy.toFixed(1)})`);
        const bit = document.createElementNS(NS, "path");
        bit.setAttribute("d", "M0 0 1.3 0.3 0.4 1.2Z");
        bit.setAttribute("fill", `oklch(0.9 0.06 ${b.hue})`);
        at.append(bit);
        bulb.append(at);
        const dx = (k - 1) * (2 + Math.random() * 3);
        bit.animate(
          [
            { transform: "translate(0, 0) rotate(0deg)", opacity: 1 },
            { transform: `translate(${dx.toFixed(1)}px, ${(14 + Math.random() * 8).toFixed(1)}px) rotate(${(Math.random() * 360).toFixed(0)}deg)`, opacity: 0 },
          ],
          { duration: 700 + Math.random() * 300, easing: "cubic-bezier(.5,0,.9,.6)" },
        ).onfinish = () => at.remove();
      }
      const later = setTimeout(() => {
        relights.delete(later);
        for (const a of out) a.cancel();
        for (const el of lit) {
          el.animate(
            [
              { opacity: 0 },
              { opacity: 1, offset: 0.15 },
              { opacity: 0.1, offset: 0.3 },
              { opacity: 1, offset: 0.5 },
              { opacity: 0.3, offset: 0.65 },
              { opacity: 1 },
            ],
            { duration: 700 },
          );
        }
        blown.delete(i);
      }, 4000 + Math.random() * 5000);
      relights.add(later);
    }

    /** Which bulb, if any, is under a point of the window. */
    function bulbAt(clientX: number, clientY: number): number {
      if (!svg) return -1;
      const box = svg.getBoundingClientRect();
      if (clientY < box.top || clientY > box.top + 28 * (box.height / 16)) return -1;
      const m = svg.getScreenCTM();
      if (!m) return -1;
      const p = new DOMPoint(clientX, clientY).matrixTransform(m.inverse());
      for (const [i, b] of bulbs.entries()) {
        const t = (b.tilt * Math.PI) / 180;
        const dx = p.x - (b.x - GLASS * Math.sin(t));
        const dy = p.y - (b.y + GLASS * Math.cos(t));
        if (dx * dx + dy * dy < 30) return i;
      }
      return -1;
    }

    const onPointer = (e: PointerEvent) => {
      const i = bulbAt(e.clientX, e.clientY);
      if (i >= 0) blow(i);
    };
    window.addEventListener("pointermove", onPointer, { passive: true });
    window.addEventListener("pointerdown", onPointer, { passive: true });

    const ro = new ResizeObserver(() => queueMicrotask(start));
    if (svg) ro.observe(svg);
    drip();
    const onVisibility = () => {
      for (const a of running) {
        if (document.hidden) a.pause();
        else a.play();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("pointermove", onPointer);
      window.removeEventListener("pointerdown", onPointer);
      for (const r of relights) clearTimeout(r);
      ro.disconnect();
      clearTimeout(dripTimer);
      document.removeEventListener("visibilitychange", onVisibility);
      for (const a of running) a.cancel();
    };
  });
</script>

<svelte:window bind:innerWidth={width} />

<svg
  bind:this={svg}
  class="pointer-events-none fixed inset-x-0 top-8 z-[399] h-4 w-full overflow-visible"
  aria-hidden="true"
>
  <defs>
    {#each HUES as h (h.hue)}
      <radialGradient id="bulb-glow-{h.hue}">
        <stop offset="0" stop-color="oklch(0.85 {h.chroma} {h.hue})" stop-opacity="0.6" />
        <stop offset="1" stop-color="oklch(0.85 {h.chroma} {h.hue})" stop-opacity="0" />
      </radialGradient>
    {/each}
  </defs>

  {#each icicles as c, i (i)}
    <g transform="translate({c.x.toFixed(1)} 0)">
      <path
        d="M{-c.w} 0Q{-c.w * 0.4} {c.len * 0.6} 0 {c.len}Q{c.w * 0.4} {c.len * 0.6} {c.w} 0Z"
        fill="oklch(0.93 0.03 230 / 0.85)"
      />
      <path d="M{-c.w * 0.45} 0.6Q{-c.w * 0.2} {c.len * 0.5} 0 {c.len * 0.8}" stroke="white" stroke-opacity="0.7" stroke-width="0.4" fill="none" />
      {#if c.drips}
        <circle data-drop cx="0" cy={c.len + 1} r="0.9" fill="oklch(0.93 0.04 230)" opacity="0" class="drop" />
      {/if}
    </g>
  {/each}

  <path d={loops.join("")} fill="none" stroke={WIRE} stroke-width="1.1" />
  {#each pins as x, i (i)}
    <rect x={x - 1.3} y="-0.4" width="2.6" height="2" rx="0.6" fill={WIRE} />
  {/each}

  {#each bulbs as b, i (i)}
    <g data-bulb={i} transform="translate({b.x.toFixed(1)} {b.y.toFixed(1)})">
      <g data-sway class="sway">
        <g transform="rotate({b.tilt.toFixed(1)}) scale(1.2)">
          <g data-lit>
            <g data-glow opacity="0.18">
              <circle cx="0" cy="6" r="8" fill="url(#bulb-glow-{b.hue})" />
            </g>
          </g>
          <path d={BULB} fill="oklch(0.42 {b.chroma * 0.7} {b.hue})" />
          <g data-lit>
            <g data-glow opacity="0.18">
              <path d={BULB} fill="oklch(0.8 {b.chroma} {b.hue})" />
              <path d="M0 4.4C-.9 4.8-1 6.4-.6 7.4" stroke="oklch(0.97 0.05 {b.hue})" stroke-width="0.9" stroke-linecap="round" fill="none" />
            </g>
          </g>
          <circle data-flash class="flash" cx="0" cy="5.6" r="3.4" fill="oklch(0.98 0.04 {b.hue})" opacity="0" />
          <rect x="-1.35" y="0.2" width="2.7" height="2.6" rx="0.5" fill="oklch(0.3 0.05 150)" />
        </g>
      </g>
    </g>
  {/each}
</svg>

<style>
  .sway {
    transform-box: view-box;
    transform-origin: 0 0;
  }
  .drop,
  .flash {
    transform-box: fill-box;
    transform-origin: center;
  }
</style>
