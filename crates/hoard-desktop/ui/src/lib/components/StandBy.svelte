<script lang="ts" module>
  let nextId = 0;
</script>

<script lang="ts">
  /**
   * The cover a dashboard card shows when a game has no art: a nod to
   * Fallout's "Please stand by" screen, drawn from the broadcast test pattern
   * it borrows from rather than traced: the lit phosphor screen, the grid, the
   * big ring and its corner targets, the X, the inner circle with its two
   * shaded wedges, the ladder below. The headdress at the top of the original
   * is left out on purpose. The text is part of the drawing, so it is not
   * translated, and the palette is the screen's own olive, not the accent.
   *
   * At Halloween the inner circle is a jack-o'-lantern, in the same ink: the
   * needle stops at the circle and curls into its stem, the wedges become its
   * eyes and a grin goes under the lettering. The little numbers go, they
   * would sit on an eye.
   *
   * At Christmas it is a snow globe: a fir and its star over the lettering, a
   * drift and a snowman under it, the ladder turned into the stand, and snow
   * falling inside the glass.
   */
  import { christmas, halloween } from "../stores/theme";

  // Each card carries its own copy, and a pattern id has to be unique in the page.
  const uid = `standby-${nextId++}`;

  const INK = "#262d1c";
  const C = 100;
  const polar = (r: number, deg: number) => {
    const a = (deg * Math.PI) / 180;
    return { x: C + r * Math.cos(a), y: C + r * Math.sin(a) };
  };
  // A filled pie slice of the inner circle, the shaded wedges of the original.
  const wedge = (r: number, from: number, to: number) => {
    const a = polar(r, from);
    const b = polar(r, to);
    return `M${C} ${C}L${a.x} ${a.y}A${r} ${r} 0 0 1 ${b.x} ${b.y}Z`;
  };
  // The funnel under the inner circle, narrowing towards the bottom of the ring.
  const ladder = [52, 42, 33, 25, 18, 12, 7].map((w, i) => ({ y: 142 + i * 6.2, w }));
  const numbers = ["2", "3", "4", "5"];
  // Christmas: the globe's snow, each flake on its own clock.
  const FLAKES = Array.from({ length: 16 }, () => ({
    x: 64 + Math.random() * 72,
    r: 0.8 + Math.random() * 0.9,
    o: 0.35 + Math.random() * 0.4,
    drift: (Math.random() - 0.5) * 8,
    dur: 5 + Math.random() * 5,
    delay: Math.random() * 10,
  }));
</script>

<div class="standby relative h-full w-full overflow-hidden" aria-hidden="true">
  <svg class="absolute inset-0 h-full w-full" preserveAspectRatio="none">
    <defs>
      <pattern id="{uid}-grid" width="34" height="26" patternUnits="userSpaceOnUse">
        <path d="M34 0H0V26" fill="none" stroke={INK} stroke-width="1.2" />
      </pattern>
    </defs>
    <rect width="100%" height="100%" fill="url(#{uid}-grid)" opacity="0.32" />
  </svg>

  {#each ["-left-[3%] top-[3%]", "-right-[3%] top-[3%]", "-left-[3%] bottom-[3%]", "-right-[3%] bottom-[3%]"] as spot (spot)}
    <svg class="absolute aspect-square w-[30%] {spot}" viewBox="0 0 60 60" fill="none">
      <g stroke={INK} stroke-linecap="round">
        <circle cx="30" cy="30" r="27" stroke-width="1.8" opacity="0.75" />
        <circle cx="30" cy="30" r="20" stroke-width="0.9" opacity="0.45" />
        <path d="M30 3V57M3 30H57" stroke-width="0.9" opacity="0.45" />
      </g>
      <path d="M30 30 18 10H42ZM30 30 18 50H42Z" fill={INK} opacity="0.28" />
    </svg>
  {/each}

  <svg class="absolute inset-[4%] h-[92%] w-[92%]" viewBox="0 0 200 200" fill="none">
    <g stroke={INK} stroke-linecap="round">
      <path d={$halloween || $christmas ? "M100 8V60" : "M100 8V136"} stroke-width="1.4" opacity="0.7" />
      <path
        d="M37 37 72 72M163 37 128 72M37 163 72 128M163 163 128 128"
        stroke-width="1.6"
        opacity="0.75"
      />
      <circle cx="100" cy="100" r="93" stroke-width="2.4" opacity="0.85" />
    </g>
    {#if $halloween}
      <g stroke={INK} stroke-linecap="round" fill="none">
        <ellipse cx="100" cy="100" rx="17" ry="40" stroke-width="1.2" opacity="0.3" />
        <path d="M100 60C99 54 100.5 50 105 46.5" stroke-width="3.4" opacity="0.8" />
      </g>
      <path
        d="M78 91 87.5 75 97 91ZM103 91 112.5 75 122 91ZM72 114Q100 123 128 114L123 126 116 121 108 131 100 124 92 131 84 121 77 126Z"
        fill={INK}
        opacity="0.6"
      />
    {:else if $christmas}
      <!-- The snow is SMIL, which reduced motion leaves alone. -->
      <defs>
        <clipPath id="{uid}-glass"><circle cx="100" cy="100" r="38.5" /></clipPath>
      </defs>
      <g fill={INK}>
        <path d="M100 64.5 101.3 68.2H105.2L102.1 70.5 103.3 74.2 100 72 96.7 74.2 97.9 70.5 94.8 68.2H98.7Z" opacity="0.8" />
        <path d="M100 73 90 84.5H94.5L86.5 93H113.5L105.5 84.5H110Z" opacity="0.5" />
      </g>
      <g clip-path="url(#{uid}-glass)">
        <path d="M58 127Q78 117 98 123T142 119V145H58Z" fill={INK} opacity="0.22" />
        <g stroke={INK} stroke-width="1.3" fill="none" opacity="0.75">
          <circle cx="117" cy="125.5" r="5.6" />
          <circle cx="117" cy="116.6" r="3.8" />
          <path d="M111.6 121 107.8 118.6M122.4 121 126 118" stroke-linecap="round" />
        </g>
        <g fill={INK} opacity="0.75">
          <circle cx="115.7" cy="115.9" r="0.7" />
          <circle cx="118.3" cy="115.9" r="0.7" />
          <path d="M117 117.3 120.2 118 117 118.5Z" />
          <path d="M113.4 113.4H120.6L119.6 112.6V108.6H114.4V112.6Z" opacity="0.85" />
        </g>
        {#each FLAKES as f, i (i)}
          <circle cx={f.x} cy="0" r={f.r} fill={INK} opacity={f.o}>
            <animateTransform
              attributeName="transform"
              type="translate"
              values="0 {56};{f.drift} {100};0 {146}"
              dur="{f.dur}s"
              begin="-{f.delay}s"
              repeatCount="indefinite"
            />
          </circle>
        {/each}
      </g>
      <path d="M68 140.5H132L139 156H61Z" fill={INK} opacity="0.55" />
      <path d="M58 156H142" stroke={INK} stroke-width="2.4" stroke-linecap="round" opacity="0.7" />
    {:else}
      <path d={wedge(40, 205, 240)} fill={INK} opacity="0.55" />
      <path d={wedge(40, 25, 60)} fill={INK} opacity="0.55" />
      <path d="M97 62 103 62 106 140 94 140Z" fill={INK} opacity="0.35" />
    {/if}
    <circle cx="100" cy="100" r="40" stroke={INK} stroke-width="2" opacity="0.85" />
    {#each $halloween || $christmas ? [] : numbers as n, i (n)}
      {@const p = polar(30, -68 + i * 11)}
      {@const q = polar(30, 112 + i * 11)}
      <text x={p.x} y={p.y} fill={INK} font-size="6.5" font-weight="700" text-anchor="middle" opacity="0.6"
        >{n}</text
      >
      <text x={q.x} y={q.y} fill={INK} font-size="6.5" font-weight="700" text-anchor="middle" opacity="0.6"
        >{n}</text
      >
    {/each}
    <g stroke={INK} stroke-linecap="round" stroke-width="2" opacity="0.7">
      {#each $christmas ? [] : ladder as l (l.y)}
        <path d="M{C - l.w} {l.y}H{C + l.w}" />
      {/each}
    </g>
    <!-- Condensed by `textLength`: the font has no narrow cut, and the
         original's lettering is tall and tight. -->
    <text
      x="100"
      y="107.8"
      text-anchor="middle"
      textLength="174"
      lengthAdjust="spacingAndGlyphs"
      fill={INK}
      font-size="22"
      font-weight="800"
      class="font-sans"
      opacity="0.92">PLEASE STAND BY</text
    >
  </svg>

  <div class="scanlines pointer-events-none absolute inset-0"></div>
</div>

<style>
  /* The lit screen: bright in the middle, falling off to near black at the
     edges, as on a CRT warming up. */
  .standby {
    background:
      radial-gradient(ellipse 70% 45% at 50% 30%, rgb(206 219 196 / 0.55), transparent 70%),
      radial-gradient(
        ellipse 85% 75% at 50% 48%,
        #b9c6a8 0%,
        #8f9c78 34%,
        #56613d 62%,
        #1e2412 88%,
        #0b0d06 100%
      );
  }
  .scanlines {
    background: repeating-linear-gradient(to bottom, rgb(0 0 0 / 0.06) 0 1px, transparent 1px 3px);
  }
</style>
