<script lang="ts">
  /**
   * The sky over Christmas's title bar. All of New Year's Eve and New Year's
   * Day, small fireworks every few seconds, and a proper show for the first
   * quarter of an hour of the new year. On the night of the 5th of January,
   * the star the Three Kings followed crosses the bar every few minutes, east
   * to west.
   *
   * It sits behind the bar's buttons and never takes the pointer. Each spark is
   * an element made on the spot, moved by a Web Animation and dropped when it
   * ends, and nothing goes up while the window is hidden.
   */
  import { onDestroy, onMount } from "svelte";
  import { skyShow } from "../stores/spider";
  import { fireworksPhase, isKingsNight, seasonNow } from "../stores/theme";

  const NS = "http://www.w3.org/2000/svg";
  /** The garland's colours, plus a pink one: a firework is allowed to be loud. */
  const HUES = [27, 55, 90, 150, 250, 340];
  const STAR = "oklch(0.9 0.12 88)";

  let svg = $state<SVGSVGElement>();
  let width = $state(0);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let gone = false;
  let showUntil = 0;
  let nextDay = 0;
  let nextStar = 0;
  /** What the sky was doing at the last tick: a night's first firework or
   *  star goes up as soon as the night starts, not up to minutes into it. */
  let wasPhase: string | null = null;
  let wasKings = false;

  function rand(a: number, b: number) {
    return a + Math.random() * (b - a);
  }

  function make<K extends keyof SVGElementTagNameMap>(
    tag: K,
    attrs: Record<string, string | number>,
  ): SVGElementTagNameMap[K] {
    const el = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
    return el;
  }

  /** A rocket from the bottom of the bar, then its burst. Clear of the brand on
   *  the left and the window buttons on the right. */
  function firework() {
    if (!svg || width < 360) return;
    const x = rand(120, width - 270);
    const y = rand(12, 18);
    const hue = HUES[Math.floor(Math.random() * HUES.length)];
    const g = make("g", { transform: `translate(${x.toFixed(1)} ${y.toFixed(1)})` });
    svg.append(g);
    const rocket = make("circle", { r: 0.9, fill: `oklch(0.92 0.06 ${hue})` });
    g.append(rocket);
    const climb = rocket.animate(
      [
        { transform: `translate(${rand(-3, 3).toFixed(1)}px, ${(34 - y).toFixed(1)}px)`, opacity: 0.3 },
        { transform: "translate(0, 0)", opacity: 1 },
      ],
      { duration: rand(380, 520), easing: "cubic-bezier(.25,.6,.45,1)" },
    );
    climb.onfinish = () => {
      rocket.remove();
      burst(g, hue);
    };
  }

  function burst(g: SVGGElement, hue: number) {
    const reach = rand(10, 14);
    // The glow it throws on the bar, then the white flash at its heart.
    const halo = make("circle", { r: reach, fill: `oklch(0.75 0.16 ${hue})` });
    g.append(halo);
    halo.animate(
      [
        { transform: "scale(0.3)", opacity: 0.35 },
        { transform: "scale(1)", opacity: 0 },
      ],
      { duration: 700, easing: "ease-out" },
    ).onfinish = () => halo.remove();
    const flash = make("circle", { r: 3.2, fill: "white" });
    g.append(flash);
    flash.animate(
      [
        { transform: "scale(0.4)", opacity: 1 },
        { transform: "scale(1.7)", opacity: 0 },
      ],
      { duration: 280, easing: "ease-out" },
    ).onfinish = () => flash.remove();

    const n = 16 + Math.floor(Math.random() * 8);
    let left = n;
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 + rand(-0.15, 0.15);
      const d = reach * rand(0.75, 1.05);
      const dx = Math.cos(a) * d;
      const dy = Math.sin(a) * d;
      // Every third spark burns white-hot, the rest in the rocket's colour.
      const hot = i % 3 === 0;
      const spark = make("circle", {
        r: rand(1, 1.45).toFixed(2),
        fill: hot ? `oklch(0.97 0.05 ${hue})` : `oklch(0.84 0.19 ${hue})`,
      });
      g.append(spark);
      spark.animate(
        [
          { transform: "translate(0, 0)", opacity: 1 },
          { transform: `translate(${dx.toFixed(1)}px, ${dy.toFixed(1)}px)`, opacity: 1, offset: 0.4 },
          { transform: `translate(${(dx * 1.05).toFixed(1)}px, ${(dy * 1.05 + 1.5).toFixed(1)}px)`, opacity: 0.9, offset: 0.7 },
          // Then they droop as they burn out.
          { transform: `translate(${(dx * 1.1).toFixed(1)}px, ${(dy * 1.1 + 4).toFixed(1)}px)`, opacity: 0 },
        ],
        { duration: rand(1100, 1500), easing: "cubic-bezier(.15,.75,.35,1)" },
      ).onfinish = () => {
        spark.remove();
        if (--left === 0) g.remove();
      };
    }
  }

  /** The Kings' star: in from the right, a little downhill, out on the left,
   *  dropping glitter behind it. */
  function shootingStar() {
    if (!svg || width < 200) return;
    const y0 = rand(4, 10);
    const y1 = y0 + rand(8, 14);
    const x0 = width + 30;
    const x1 = -70;
    const angle = (Math.atan2(y1 - y0, x1 - x0) * 180) / Math.PI;
    const ms = rand(1700, 2300);

    const g = make("g", {});
    const head = make("g", { transform: `rotate(${(angle + 180).toFixed(1)})` });
    head.append(make("path", { d: "M0 -1.1 46 0 0 1.1Z", fill: "url(#sky-tail)" }));
    head.append(make("circle", { r: 3.2, fill: STAR, opacity: 0.25 }));
    g.append(head);
    g.append(
      make("path", {
        d: "M0 -3.4 0.8 -0.8 3.4 0 0.8 0.8 0 3.4 -0.8 0.8 -3.4 0 -0.8 -0.8Z",
        fill: STAR,
      }),
    );
    svg.append(g);
    const flight = g.animate(
      [
        { transform: `translate(${x0}px, ${y0.toFixed(1)}px)` },
        { transform: `translate(${x1}px, ${y1.toFixed(1)}px)` },
      ],
      { duration: ms, easing: "linear" },
    );

    const started = performance.now();
    const glitter = setInterval(() => {
      if (!svg) return;
      const t = Math.min(1, (performance.now() - started) / ms);
      const bit = make("circle", {
        cx: (x0 + (x1 - x0) * t + rand(-2, 2)).toFixed(1),
        cy: (y0 + (y1 - y0) * t + rand(-1.5, 1.5)).toFixed(1),
        r: rand(0.4, 0.8).toFixed(2),
        fill: STAR,
      });
      svg.append(bit);
      bit.animate(
        [
          { transform: "translateY(0)", opacity: 0.9 },
          { transform: "translateY(3px)", opacity: 0 },
        ],
        { duration: rand(500, 900), easing: "ease-in" },
      ).onfinish = () => bit.remove();
    }, 70);
    flight.onfinish = () => {
      clearInterval(glitter);
      g.remove();
    };
  }

  function tick() {
    if (gone) return;
    const now = Date.now();
    const d = seasonNow();
    const phase = now < showUntil ? "show" : fireworksPhase(d);
    const kingsNight = isKingsNight(d);
    if (phase === "day" && wasPhase !== "day") nextDay = now;
    if (kingsNight && !wasKings) nextStar = now;
    wasPhase = phase;
    wasKings = kingsNight;
    if (!document.hidden) {
      if (phase === "show") {
        firework();
        if (Math.random() < 0.3) setTimeout(firework, rand(120, 420));
      } else if (phase === "day" && now >= nextDay) {
        firework();
        if (Math.random() < 0.25) setTimeout(firework, rand(150, 450));
        nextDay = now + rand(3000, 10000);
      }
      if (kingsNight && now >= nextStar) {
        shootingStar();
        nextStar = now + rand(70000, 200000);
      }
    }
    timer = setTimeout(tick, phase === "show" ? rand(500, 1600) : phase === "day" ? 1000 : 5000);
  }

  let seen = $skyShow;
  $effect(() => {
    if ($skyShow === seen) return;
    seen = $skyShow;
    if ($skyShow?.what === "star") shootingStar();
    else if ($skyShow?.what === "fireworks") {
      showUntil = Date.now() + 15000;
      clearTimeout(timer);
      tick();
    }
  });

  onMount(tick);
  onDestroy(() => {
    gone = true;
    clearTimeout(timer);
  });
</script>

<svg
  bind:this={svg}
  bind:clientWidth={width}
  class="pointer-events-none absolute inset-0 -z-10 h-full w-full overflow-hidden"
  aria-hidden="true"
>
  <defs>
    <linearGradient id="sky-tail">
      <stop offset="0" stop-color={STAR} stop-opacity="0.9" />
      <stop offset="1" stop-color={STAR} stop-opacity="0" />
    </linearGradient>
  </defs>
</svg>
