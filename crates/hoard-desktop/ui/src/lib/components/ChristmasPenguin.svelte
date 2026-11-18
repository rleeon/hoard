<script lang="ts">
  /**
   * Christmas's penguin: the rail's empty stretch between the menu and its
   * footer turned into a bit of snowy ground, with a small fir in the corner
   * and a black, white and orange penguin in a Father Christmas hat and a
   * scarf living on it. Snow falls
   * over the whole stretch, slowly.
   *
   * It behaves like the Halloween spider: it waddles in short bursts and rests
   * between them (moving all the time reads as "busy"), its eyes follow the
   * pointer anywhere in the window, and hovering it makes it happy and keeps it
   * put. Its own tricks: sometimes it slips on the ice at the end of a walk, a
   * flake lands on its beak and it sneezes, it shakes the snow off, it flaps.
   * On New Year's Day it wears a party hat and blows a party horn, on the 5th
   * and 6th of January the Three Kings' crown, and on the afternoon of the 6th
   * it has its suitcase packed and keeps waving goodbye.
   *
   * It takes whatever height that stretch has and draws nothing when there is
   * too little for the ground and the penguin. Every move is a Web Animation
   * and every timer stops while the window is hidden.
   *
   * The arrows and the controller land on it like on the spider
   * (`data-nav-stop`) and it greets. Enter, the controller's A or a click get a
   * trick out of it, never the same one twice running.
   */
  import { onDestroy, onMount, tick } from "svelte";
  import { penguinTrick, type PenguinTrick } from "../stores/spider";
  import { isFarewell, kings, newYear, seasonNow } from "../stores/theme";

  const SIZE = { w: 38, h: 49 };

  // Near-black with a grey rim: the rail is black too, and an outline is the
  // only thing that keeps a black penguin from vanishing into it.
  const BODY = "oklch(0.19 0.005 260)";
  const EDGE = "oklch(0.52 0.01 260)";
  const BELLY = "oklch(0.96 0.012 90)";
  const ORANGE = "oklch(0.78 0.16 66)";
  const HAT = "oklch(0.58 0.2 27)";
  const SCARF = "oklch(0.55 0.13 152)";
  const GOLD = "oklch(0.84 0.14 88)";
  const SNOW = "oklch(0.9 0.015 245)";

  const EYES = [
    { x: 12.9, y: 15.8 },
    { x: 19.1, y: 15.8 },
  ];
  const REST_LOOK = { x: 0, y: 0.4 };

  // ---- the ground

  let height = $state(0);
  let width = $state(0);
  const fits = $derived(height >= SIZE.h + 26 && width >= 120);
  const treeH = $derived(Math.min(74, height - 22));
  const showTree = $derived(treeH >= 44 && width >= 170);
  const treeW = $derived(showTree ? (treeH * 56) / 70 : 0);
  /** Packed to leave on the 6th: the suitcase stands at its left. */
  let leaving = $state(isFarewell(seasonNow()));
  /** Where the penguin's left edge can go, the suitcase's room included. */
  const minX = $derived(leaving ? 15 : 4);
  const maxX = $derived(Math.max(minX, width - treeW - SIZE.w - 4));

  /** Drifts along the bottom, rolled once per width so a resize doesn't jitter. */
  const ground = $derived.by(() => {
    if (!width) return "";
    const top = (h: number) => (18 - h).toFixed(1);
    let d = `M0 18V${top(9)}`;
    let x = 0;
    while (x < width) {
      const step = 26 + ((x * 7919) % 31);
      const peak = 9 + ((x * 104729) % 5);
      d += `Q${(x + step / 2).toFixed(1)} ${top(peak + 2)} ${Math.min(width, x + step).toFixed(1)} ${top(8 + ((x * 31) % 3))}`;
      x += step;
    }
    return `${d}V18Z`;
  });

  /** The snow is rolled once, its places as a share of the width, and a
   *  bigger stretch only shows more of it. Rolled from the size instead, every
   *  pixel of a window being dragged bigger threw the whole snowfall away and
   *  restarted every animation in the rail. */
  const FLAKES = Array.from({ length: 28 }, () => ({
    left: Math.random() * 100,
    size: 1.6 + Math.random() * 2.4,
    opacity: 0.35 + Math.random() * 0.5,
    drift: (Math.random() - 0.5) * 22,
    dur: 8000 + Math.random() * 8000,
  }));
  const flakeCount = $derived(fits ? Math.max(8, Math.min(FLAKES.length, Math.round((width * height) / 2600))) : 0);
  const flakes = $derived(FLAKES.slice(0, flakeCount));

  const BULBS = [
    { x: 16, y: 55, hue: 27 },
    { x: 33, y: 57, hue: 90 },
    { x: 26.5, y: 46.5, hue: 250 },
    { x: 18, y: 39, hue: 90 },
    { x: 31.5, y: 37, hue: 27 },
    { x: 22.5, y: 26.5, hue: 250 },
    { x: 28.5, y: 19, hue: 27 },
  ];

  // ---- state

  let x = $state(0);
  let placed = false;
  let walking = false;
  let happy = $state(false);

  let root = $state<HTMLDivElement>();
  let mover = $state<HTMLDivElement>();
  let leaner = $state<HTMLDivElement>();
  let art = $state<SVGSVGElement>();
  let body = $state<SVGGElement>();
  let hat = $state<SVGGElement>();
  let bobble = $state<SVGGElement>();
  let eyes = $state<SVGGElement>();
  let pupils = $state<SVGGElement>();
  let flipL = $state<SVGGElement>();
  let flipR = $state<SVGGElement>();
  let footL = $state<SVGGElement>();
  let footR = $state<SVGGElement>();
  let tail = $state<SVGGElement>();
  let noseFlake = $state<SVGCircleElement>();
  let spray = $state<SVGGElement>();
  let shaken = $state<SVGGElement>();
  let horn = $state<SVGGElement>();

  let walkTimer: ReturnType<typeof setTimeout> | undefined;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let gait: Animation[] = [];
  /** The snowfall's and the tree's animations, by element, so a resize only
   *  touches what it has to. */
  const ambient = new Map<Element, Animation>();
  /** The height the snow is falling through now. */
  let fallHeight = 0;
  let ambientTimer: ReturnType<typeof setTimeout> | undefined;
  let lean = 0;
  let gone = false;
  let busy = false;

  const tune = { speed: 24, beat: 170, restMin: 2.5, restMax: 8, idleMin: 2.2, idleMax: 5, lookReach: 0.9 };
  const rand = (a: number, b: number) => a + Math.random() * (b - a);
  const placeAt = (px: number) => `translateX(${px}px)`;

  function whenVisible(fn: () => void) {
    if (gone) return;
    if (!document.hidden) return fn();
    const wake = () => {
      if (document.hidden) return;
      document.removeEventListener("visibilitychange", wake);
      if (!gone) fn();
    };
    document.addEventListener("visibilitychange", wake);
  }

  function setLean(deg: number, ms = 220) {
    if (!leaner || deg === lean) return;
    const from = `rotate(${lean}deg)`;
    const to = `rotate(${deg}deg)`;
    leaner.style.transform = to;
    leaner.animate([{ transform: from }, { transform: to }], { duration: ms, easing: "ease-out" });
    lean = deg;
  }

  // ---- little moves

  function startGait() {
    if (gait.length > 0) return;
    const beat = { duration: tune.beat, iterations: Infinity, direction: "alternate" as const, easing: "ease-in-out" };
    if (body) gait.push(body.animate([{ transform: "rotate(-7deg)" }, { transform: "rotate(7deg)" }], beat));
    if (footL) gait.push(footL.animate([{ transform: "translateY(0)" }, { transform: "translateY(-1.5px)" }], beat));
    if (footR) gait.push(footR.animate([{ transform: "translateY(-1.5px)" }, { transform: "translateY(0)" }], beat));
    if (flipL) gait.push(flipL.animate([{ transform: "rotate(4deg)" }, { transform: "rotate(16deg)" }], beat));
    if (flipR) gait.push(flipR.animate([{ transform: "rotate(-16deg)" }, { transform: "rotate(-4deg)" }], beat));
    if (tail) gait.push(tail.animate([{ transform: "rotate(-10deg)" }, { transform: "rotate(12deg)" }], { ...beat, duration: tune.beat * 1.6 }));
    if (bobble) gait.push(bobble.animate([{ transform: "rotate(-14deg)" }, { transform: "rotate(10deg)" }], beat));
  }

  function stopGait() {
    for (const a of gait) a.cancel();
    gait = [];
  }

  function wobbleHat() {
    hat?.animate(
      [
        { transform: "rotate(0deg)" },
        { transform: "rotate(-8deg)", offset: 0.25 },
        { transform: "rotate(5deg)", offset: 0.55 },
        { transform: "rotate(-2deg)", offset: 0.8 },
        { transform: "rotate(0deg)" },
      ],
      { duration: 700, easing: "ease-out" },
    );
    bobble?.animate(
      [{ transform: "rotate(0deg)" }, { transform: "rotate(-28deg)", offset: 0.3 }, { transform: "rotate(14deg)", offset: 0.65 }, { transform: "rotate(0deg)" }],
      { duration: 900, easing: "ease-out" },
    );
  }

  function settle() {
    body?.animate(
      [
        { transform: "scale(1)" },
        { transform: "scale(1.07, 0.92)", offset: 0.3 },
        { transform: "scale(0.97, 1.03)", offset: 0.65 },
        { transform: "scale(1)" },
      ],
      { duration: 380, easing: "ease-out" },
    );
    wobbleHat();
  }

  function crouch(then: () => void) {
    body?.animate([{ transform: "scale(1)" }, { transform: "scale(1.05, 0.9)" }, { transform: "scale(1)" }], {
      duration: 160,
      easing: "ease-in-out",
    });
    walkTimer = setTimeout(then, 130);
  }

  function blink() {
    const shut = [{ transform: "scaleY(1)" }, { transform: "scaleY(0.1)" }, { transform: "scaleY(1)" }];
    eyes?.animate(shut, { duration: 160 });
    if (Math.random() < 0.3) setTimeout(() => eyes?.animate(shut, { duration: 160 }), 230);
  }

  function flap(times = 3, deg = 48) {
    const opts = { duration: 120, iterations: times * 2, direction: "alternate" as const, easing: "ease-in-out" };
    flipL?.animate([{ transform: "rotate(0deg)" }, { transform: `rotate(${deg}deg)` }], opts);
    flipR?.animate([{ transform: "rotate(0deg)" }, { transform: `rotate(${-deg}deg)` }], opts);
  }

  function tapFoot() {
    footR?.animate([{ transform: "rotate(0deg)" }, { transform: "rotate(-14deg)" }], {
      duration: 120,
      iterations: 4,
      direction: "alternate",
      easing: "ease-in-out",
    });
  }

  function lookAround() {
    if (!pupils) return;
    const frame = (fx: number, fy: number, offset?: number) => ({
      transform: `translate(${fx}px, ${fy}px)`,
      ...(offset === undefined ? {} : { offset }),
    });
    pupils.animate(
      [
        frame(REST_LOOK.x, REST_LOOK.y),
        frame(-0.9, 0.3, 0.15),
        frame(-0.9, 0.3, 0.45),
        frame(0.9, 0.3, 0.6),
        frame(0.9, 0.3, 0.85),
        frame(REST_LOOK.x, REST_LOOK.y),
      ],
      { duration: 2600, easing: "ease-in-out" },
    );
  }

  /** Shakes the snow off: a quick shiver and a few crumbs falling away. */
  function shakeOff() {
    busy = true;
    body?.animate(
      [
        { transform: "rotate(0deg)" },
        { transform: "rotate(-8deg)" },
        { transform: "rotate(8deg)" },
        { transform: "rotate(-7deg)" },
        { transform: "rotate(6deg)" },
        { transform: "rotate(0deg)" },
      ],
      { duration: 520, easing: "ease-in-out" },
    );
    wobbleHat();
    if (shaken) {
      for (const [i, c] of [...shaken.children].entries()) {
        const side = i % 2 === 0 ? -1 : 1;
        c.animate(
          [
            { transform: "translate(0, 0)", opacity: 0 },
            { transform: `translate(${side * 3}px, -1px)`, opacity: 1, offset: 0.25 },
            { transform: `translate(${side * (6 + i)}px, 12px)`, opacity: 0 },
          ],
          { duration: 700, delay: 80 * i, easing: "ease-in" },
        );
      }
    }
    setTimeout(() => (busy = false), 800);
  }

  /** A flake lands on the beak, the eyes cross to look at it, and it sneezes. */
  function sneeze() {
    if (!noseFlake || !pupils || !eyes) return;
    busy = true;
    const fall = noseFlake.animate(
      [
        { transform: "translate(-4px, -30px)", opacity: 0 },
        { transform: "translate(1px, -18px)", opacity: 1, offset: 0.3 },
        { transform: "translate(-1.5px, -8px)", offset: 0.65 },
        { transform: "translate(0, 0)", opacity: 1 },
      ],
      { duration: 1900, easing: "ease-out", fill: "forwards" },
    );
    // Cross-eyed: each pupil towards the middle.
    const left = pupils.children[0] as SVGGElement | undefined;
    const right = pupils.children[1] as SVGGElement | undefined;
    const cross = { duration: 1500, delay: 1300, easing: "ease-in-out" };
    left?.animate([{ transform: "translate(0, 0)" }, { transform: "translate(0.8px, 0.7px)", offset: 0.2 }, { transform: "translate(0.8px, 0.7px)", offset: 0.8 }, { transform: "translate(0, 0)" }], cross);
    right?.animate([{ transform: "translate(0, 0)" }, { transform: "translate(-0.8px, 0.7px)", offset: 0.2 }, { transform: "translate(-0.8px, 0.7px)", offset: 0.8 }, { transform: "translate(0, 0)" }], cross);
    fall.finished
      .then(() => new Promise((r) => setTimeout(r, 900)))
      .then(() => {
        if (gone) return;
        // The wind-up: head back, eyes shut.
        eyes?.animate([{ transform: "scaleY(1)" }, { transform: "scaleY(0.15)", offset: 0.2 }, { transform: "scaleY(0.15)", offset: 0.85 }, { transform: "scaleY(1)" }], { duration: 900 });
        body?.animate(
          [
            { transform: "rotate(0deg) scale(1)" },
            { transform: "rotate(-5deg) scale(0.98, 1.04)", offset: 0.45 },
            { transform: "rotate(4deg) scale(1.1, 0.88)", offset: 0.6 },
            { transform: "rotate(-1deg) scale(0.98, 1.02)", offset: 0.8 },
            { transform: "rotate(0deg) scale(1)" },
          ],
          { duration: 900, easing: "ease-out" },
        );
        setTimeout(() => {
          if (gone) return;
          wobbleHat();
          noseFlake?.animate([{ transform: "translate(0, 0)", opacity: 1 }, { transform: "translate(3px, -6px) scale(0.3)", opacity: 0 }], {
            duration: 300,
            fill: "forwards",
            easing: "ease-out",
          });
          if (spray) {
            for (const [i, c] of [...spray.children].entries()) {
              const dx = (i - 1) * 3;
              c.animate(
                [
                  { transform: "translate(0, 0) scale(0.6)", opacity: 0.9 },
                  { transform: `translate(${dx}px, ${2 + i}px) scale(1)`, opacity: 0 },
                ],
                { duration: 380, easing: "ease-out" },
              );
            }
          }
          busy = false;
        }, 540);
      });
  }

  function hello() {
    happy = true;
    art?.animate(
      [
        { transform: "none" },
        { transform: "translateY(-4px) scale(1.06)", offset: 0.4 },
        { transform: "none" },
      ],
      { duration: 380, easing: "ease-out" },
    );
    flap(3, 55);
    wobbleHat();
  }

  /** New Year's Day: a party horn, unrolled twice. */
  function blowHorn() {
    if (!horn) return;
    busy = true;
    const puff = { transform: "scale(1.05, 0.96)" };
    body?.animate(
      [{ transform: "scale(1)" }, { ...puff, offset: 0.15 }, { transform: "scale(1)", offset: 0.45 }, { ...puff, offset: 0.6 }, { transform: "scale(1)" }],
      { duration: 1400, easing: "ease-out" },
    );
    horn.animate(
      [
        { transform: "scaleX(0)" },
        { transform: "scaleX(1)", offset: 0.15 },
        { transform: "scaleX(1)", offset: 0.35 },
        { transform: "scaleX(0)", offset: 0.48 },
        { transform: "scaleX(1)", offset: 0.62 },
        { transform: "scaleX(1)", offset: 0.82 },
        { transform: "scaleX(0)" },
      ],
      { duration: 1400, easing: "ease-in-out" },
    );
    setTimeout(() => (busy = false), 1500);
  }

  /** The 6th: a flipper up, waving goodbye. */
  function wave() {
    busy = true;
    flipR?.animate(
      [
        { transform: "rotate(0deg)" },
        { transform: "rotate(-150deg)", offset: 0.18 },
        { transform: "rotate(-122deg)", offset: 0.32 },
        { transform: "rotate(-156deg)", offset: 0.46 },
        { transform: "rotate(-122deg)", offset: 0.6 },
        { transform: "rotate(-156deg)", offset: 0.74 },
        { transform: "rotate(-145deg)", offset: 0.85 },
        { transform: "rotate(0deg)" },
      ],
      { duration: 1800, easing: "ease-in-out" },
    );
    body?.animate(
      [{ transform: "rotate(0deg)" }, { transform: "rotate(-4deg)", offset: 0.2 }, { transform: "rotate(-4deg)", offset: 0.85 }, { transform: "rotate(0deg)" }],
      { duration: 1800, easing: "ease-in-out" },
    );
    setTimeout(() => (busy = false), 1900);
  }

  /** Enter, A or a click: whatever trick it did not do last time. */
  let lastTrick: PenguinTrick | null = null;
  function trick() {
    if (walking || busy) return;
    const pool: PenguinTrick[] = ["slip", "sneeze", "shake", "flap"];
    if ($newYear) pool.push("horn");
    if (leaving) pool.push("wave");
    const fresh = pool.filter((t) => t !== lastTrick);
    const what = fresh[Math.floor(Math.random() * fresh.length)];
    lastTrick = what;
    // The happy face has no pupils to cross for the sneeze; back to the eyes.
    happy = false;
    void tick().then(() => act(what));
  }

  /** A day's own trick as soon as the day comes, or the app opens on it,
   *  rather than whenever the idle loop's dice say: the party horn on New
   *  Year's Day, the wave when the suitcase appears. */
  function soon(fn: () => void, tries = 6) {
    setTimeout(() => {
      if (gone) return;
      if (walking || busy) {
        if (tries > 1) soon(fn, tries - 1);
        return;
      }
      happy = false;
      void tick().then(fn);
    }, 1200);
  }

  let hornDay = false;
  $effect(() => {
    if ($newYear && !hornDay) soon(blowHorn);
    hornDay = $newYear;
  });

  // ---- walking

  function rest() {
    walking = false;
    stopGait();
    setLean(0);
    walkTimer = setTimeout(() => whenVisible(burst), rand(tune.restMin * 1000, tune.restMax * 1000));
  }

  function burst() {
    if (happy || busy) return rest();
    // Somewhere it isn't, never too close: a two-pixel shuffle looks like a glitch.
    let to = x;
    for (let tries = 0; tries < 8 && Math.abs(to - x) < 28; tries++) to = rand(minX, maxX);
    if (Math.abs(to - x) < 28) return rest();
    crouch(() => walkTo(to));
  }

  function walkTo(to: number) {
    if (!mover) return rest();
    const from = x;
    const dir = Math.sign(to - from);
    const ms = Math.max(500, (Math.abs(to - from) / tune.speed) * 1000);
    walking = true;
    startGait();
    setLean(dir * 4);
    mover.style.transform = placeAt(to);
    mover.animate([{ transform: placeAt(from) }, { transform: placeAt(to) }], { duration: ms, easing: "ease-in-out" });
    x = to;
    walkTimer = setTimeout(() => {
      stopGait();
      // Now and then the snow is ice: it keeps going, arms up, leaning back.
      const room = dir > 0 ? maxX - x : x - minX;
      if (Math.random() < 0.3 && room > 14 && !happy) slip(dir, Math.min(room, rand(14, 24)));
      else {
        rest();
        settle();
      }
    }, ms);
  }

  function slip(dir: number, dist: number) {
    if (!mover) return rest();
    const from = x;
    const to = x + dir * dist;
    mover.style.transform = placeAt(to);
    mover.animate([{ transform: placeAt(from) }, { transform: placeAt(to) }], { duration: 620, easing: "cubic-bezier(.2,.7,.3,1)" });
    x = to;
    setLean(-dir * 13, 160);
    const up = { duration: 620, easing: "ease-out" };
    flipL?.animate([{ transform: "rotate(0deg)" }, { transform: "rotate(70deg)", offset: 0.3 }, { transform: "rotate(60deg)", offset: 0.8 }, { transform: "rotate(0deg)" }], up);
    flipR?.animate([{ transform: "rotate(0deg)" }, { transform: "rotate(-70deg)", offset: 0.3 }, { transform: "rotate(-60deg)", offset: 0.8 }, { transform: "rotate(0deg)" }], up);
    walkTimer = setTimeout(() => {
      setLean(0, 300);
      settle();
      rest();
    }, 620);
  }

  // ---- eyes on the pointer

  let pointer: { x: number; y: number } | null = null;
  let lastMove = 0;
  let look = { ...REST_LOOK };
  let lookRaf = 0;

  function lookTarget() {
    if (!pointer || !art) return REST_LOOK;
    const r = art.getBoundingClientRect();
    const dx = pointer.x - (r.left + r.width / 2);
    const dy = pointer.y - (r.top + r.height * 0.45);
    const dist = Math.hypot(dx, dy) || 1;
    const reach = Math.min(1, dist / 120);
    return { x: (dx / dist) * tune.lookReach * reach, y: (dy / dist) * tune.lookReach * 1.1 * reach };
  }

  function lookStep() {
    lookRaf = 0;
    const t = lookTarget();
    look = { x: look.x + (t.x - look.x) * 0.3, y: look.y + (t.y - look.y) * 0.3 };
    pupils?.style.setProperty("transform", `translate(${look.x}px, ${look.y}px)`);
    if (Math.abs(t.x - look.x) > 0.01 || Math.abs(t.y - look.y) > 0.01) lookRaf = requestAnimationFrame(lookStep);
  }

  function wantLook() {
    if (!lookRaf) lookRaf = requestAnimationFrame(lookStep);
  }

  function onPointerMove(e: PointerEvent) {
    pointer = { x: e.clientX, y: e.clientY };
    lastMove = performance.now();
    wantLook();
  }

  function onPointerOut() {
    pointer = null;
    wantLook();
  }

  function idleLoop() {
    idleTimer = setTimeout(
      () =>
        whenVisible(() => {
          const packed = isFarewell(seasonNow());
          if (packed && !leaving) soon(wave);
          leaving = packed;
          if (!happy && !walking && !busy) {
            const roll = Math.random();
            const watching = pointer && performance.now() - lastMove < 4000;
            if (leaving && roll < 0.3) wave();
            else if ($newYear && roll < 0.12) blowHorn();
            else if (roll < 0.1) sneeze();
            else if (roll < 0.2) shakeOff();
            else if (roll < 0.32) flap();
            else if (roll < 0.4) tapFoot();
            else if (roll < 0.48) wobbleHat();
            else if (roll < 0.65 && !watching) lookAround();
            else blink();
          }
          idleLoop();
        }),
      rand(tune.idleMin * 1000, tune.idleMax * 1000),
    );
  }

  // ---- ambient: the snowfall and the tree's lights

  /** Animates what has nothing running yet, and gives the snow a new fall
   *  when the stretch is a good deal taller or shorter than the one it has,
   *  each flake carrying on from where it was. */
  function startAmbient() {
    if (!root) return;
    for (const [el, a] of ambient) {
      if (el.isConnected) continue;
      a.cancel();
      ambient.delete(el);
    }
    const refall = Math.abs(height - fallHeight) > 24;
    if (refall) fallHeight = height;
    const keep = (el: Element, a: Animation) => {
      if (document.hidden) a.pause();
      ambient.set(el, a);
    };
    for (const el of root.querySelectorAll<HTMLElement>("[data-flake]")) {
      const was = ambient.get(el);
      if (was && !refall) continue;
      const drift = Number(el.dataset.drift);
      const dur = Number(el.dataset.dur);
      const at = was ? Number(was.currentTime ?? 0) : Math.random() * dur;
      was?.cancel();
      const a = el.animate(
        [
          { transform: "translate(0, -12px)" },
          { transform: `translate(${drift}px, ${fallHeight * 0.35}px)` },
          { transform: `translate(${-drift * 0.6}px, ${fallHeight * 0.7}px)` },
          { transform: `translate(${drift * 0.3}px, ${fallHeight + 8}px)` },
        ],
        { duration: dur, iterations: Infinity, easing: "linear" },
      );
      a.currentTime = at % dur;
      keep(el, a);
    }
    for (const el of root.querySelectorAll<SVGElement>("[data-bulb]")) {
      if (ambient.has(el)) continue;
      const a = el.animate(
        [{ opacity: 0.2 }, { opacity: 1, offset: 0.35 }, { opacity: 1, offset: 0.55 }, { opacity: 0.2, offset: 0.85 }, { opacity: 0.2 }],
        { duration: 5000 + Math.random() * 6000, iterations: Infinity, easing: "ease-in-out" },
      );
      a.currentTime = Math.random() * 11000;
      keep(el, a);
    }
    const star = root.querySelector<SVGElement>("[data-star]");
    if (star && !ambient.has(star)) {
      keep(
        star,
        star.animate([{ transform: "scale(1)", opacity: 0.85 }, { transform: "scale(1.18)", opacity: 1 }], {
          duration: 1800,
          iterations: Infinity,
          direction: "alternate",
          easing: "ease-in-out",
        }),
      );
    }
  }

  $effect(() => {
    // Once the window has stopped changing size, not on every pixel of it.
    void flakeCount;
    void showTree;
    void height;
    clearTimeout(ambientTimer);
    ambientTimer = setTimeout(startAmbient, 250);
  });

  $effect(() => {
    if (!fits) return;
    if (!placed || x > maxX || x < minX) {
      x = Math.round((minX + maxX) / 2);
      placed = true;
    }
  });

  $effect(() => {
    if (mover && !walking) mover.style.transform = placeAt(x);
  });

  $effect(() => {
    if (pupils) {
      pupils.style.transform = `translate(${look.x}px, ${look.y}px)`;
      wantLook();
    }
  });

  const onVisibility = () => {
    for (const a of ambient.values()) {
      if (document.hidden) a.pause();
      else a.play();
    }
  };

  onMount(() => {
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    document.documentElement.addEventListener("pointerleave", onPointerOut);
    window.addEventListener("blur", onPointerOut);
    document.addEventListener("visibilitychange", onVisibility);
    rest();
    idleLoop();
    if (leaving) soon(wave);
  });

  onDestroy(() => {
    gone = true;
    clearTimeout(walkTimer);
    clearTimeout(idleTimer);
    clearTimeout(ambientTimer);
    cancelAnimationFrame(lookRaf);
    stopGait();
    for (const a of ambient.values()) a.cancel();
    window.removeEventListener("pointermove", onPointerMove);
    document.documentElement.removeEventListener("pointerleave", onPointerOut);
    window.removeEventListener("blur", onPointerOut);
    document.removeEventListener("visibilitychange", onVisibility);
  });

  // The debug panel's buttons, to see a trick without waiting for it.
  let trickSeen = $penguinTrick;
  $effect(() => {
    if ($penguinTrick === trickSeen) return;
    trickSeen = $penguinTrick;
    if ($penguinTrick) act($penguinTrick.what);
  });

  function act(what: PenguinTrick) {
    if (walking || busy) return;
    clearTimeout(walkTimer);
    if (what === "walk") burst();
    else if (what === "sneeze") sneeze();
    else if (what === "shake") shakeOff();
    else if (what === "flap") flap();
    else if (what === "horn") blowHorn();
    else if (what === "wave") wave();
    else if (what === "slip") {
      const dir = x - minX > maxX - x ? -1 : 1;
      slip(dir, Math.min(22, dir > 0 ? maxX - x : x - minX));
      return;
    }
    if (what !== "walk") rest();
  }
</script>

<!-- `overflow-clip`, not `hidden`: a hidden box can still be scrolled, and the
     arrows centring the penguin (`scrollIntoView`) slid the whole scene up
     under it, snow, ground and tree. -->
<div class="relative min-h-0 flex-1 overflow-clip" bind:this={root} bind:clientHeight={height} bind:clientWidth={width} aria-hidden="true">
  {#if fits}
    {#each flakes as f, i (i)}
      <span
        data-flake
        data-drift={f.drift}
        data-dur={f.dur}
        class="pointer-events-none absolute top-0 rounded-full"
        style:left="{f.left}%"
        style:width="{f.size}px"
        style:height="{f.size}px"
        style:opacity={f.opacity}
        style:background={SNOW}
        style:transform="translate(0, -12px)"
      ></span>
    {/each}

    {#if showTree}
      <svg
        class="pointer-events-none absolute bottom-[5px] right-1"
        width={treeW}
        height={treeH}
        viewBox="0 0 56 70"
        fill="none"
      >
        <rect x="22.5" y="60" width="5" height="8" rx="1" fill="oklch(0.42 0.06 50)" />
        <path d="M25 30 6 62Q25 66 44 62Z" fill="oklch(0.42 0.09 155)" />
        <path d="M25 30 44 62Q36 64.4 28 64.6Z" fill="oklch(0.36 0.08 155)" />
        <path d="M25 17 10 46Q25 50 40 46Z" fill="oklch(0.45 0.1 155)" />
        <path d="M25 17 40 46Q33 48.6 27 48.8Z" fill="oklch(0.38 0.09 155)" />
        <path d="M25 6 14 30Q25 33 36 30Z" fill="oklch(0.48 0.1 155)" />
        <path d="M25 6 36 30Q31 31.6 27 31.9Z" fill="oklch(0.4 0.09 155)" />
        <g stroke={SNOW} stroke-linecap="round" fill="none">
          <path d="M8.5 61.4Q16 63.8 24 63.6" stroke-width="2.2" />
          <path d="M31 63.4Q37 63 41.5 61.6" stroke-width="1.8" />
          <path d="M12 45.4Q19 48 26 47.8" stroke-width="2" />
          <path d="M16 29.6Q21 31.6 27 31.4" stroke-width="1.8" />
          <path d="M33 47Q36.6 46.4 38.4 45.6" stroke-width="1.5" />
        </g>
        {#each BULBS as b (b.x * 100 + b.y)}
          <circle cx={b.x} cy={b.y} r="1.5" fill="oklch(0.42 0.1 {b.hue})" />
          <g data-bulb opacity="0.2">
            <circle cx={b.x} cy={b.y} r="3.6" fill="oklch(0.85 0.15 {b.hue} / 0.35)" />
            <circle cx={b.x} cy={b.y} r="1.5" fill="oklch(0.85 0.16 {b.hue})" />
          </g>
        {/each}
        <path
          data-star
          class="star"
          d="M25 0.6 26.3 4.2H30.1L27 6.4 28.2 10 25 7.8 21.8 10 23 6.4 19.9 4.2H23.7Z"
          fill="oklch(0.85 0.15 88)"
          stroke="oklch(0.66 0.13 75)"
          stroke-width="0.5"
          stroke-linejoin="round"
        />
        <!-- A present under the tree. -->
        <rect x="38" y="60.5" width="11" height="8" rx="1" fill="oklch(0.55 0.19 27)" />
        <rect x="42.6" y="60.5" width="1.8" height="8" fill="oklch(0.84 0.14 88)" />
        <rect x="38" y="63.4" width="11" height="1.6" fill="oklch(0.84 0.14 88)" />
        <path d="M43.5 60.6C41 57.4 38.6 59 40.6 60.6ZM43.5 60.6C46 57.4 48.4 59 46.4 60.6Z" fill="oklch(0.84 0.14 88)" />
      </svg>
    {/if}

    <svg class="pointer-events-none absolute inset-x-0 bottom-0" width={width} height="18" viewBox="0 0 {width} 18" preserveAspectRatio="none">
      <path d={ground} fill={SNOW} fill-opacity="0.92" />
      <path d={ground} fill="none" stroke="white" stroke-opacity="0.5" stroke-width="0.8" />
    </svg>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      bind:this={mover}
      class="absolute bottom-[4px] left-0 cursor-default rounded-md"
      style:width="{SIZE.w}px"
      style:height="{SIZE.h}px"
      tabindex="-1"
      data-nav-stop
      onpointerenter={hello}
      onpointerleave={() => (happy = false)}
      onclick={trick}
      onkeydown={(e) => {
        if (e.key !== "Enter" && e.key !== " ") return;
        e.preventDefault();
        trick();
      }}
      onfocus={(e) => {
        // The arrows put their own mark on it a moment after the focus:
        // WebKitGTK grants no `:focus-visible` to a focus moved from script.
        const el = e.currentTarget;
        queueMicrotask(() => {
          if (el.hasAttribute("data-nav-focus") || el.matches(":focus-visible")) hello();
        });
      }}
      onblur={() => (happy = false)}
    >
      <div bind:this={leaner} class="origin-bottom">
        <svg bind:this={art} viewBox="0 -3 32 41" width={SIZE.w} height={SIZE.h} class="penguin">
          <ellipse cx="16" cy="37.4" rx="10" ry="1.4" fill="black" fill-opacity="0.18" />
          {#if leaving}
            <!-- Packed for the trip, a sticker from somewhere sunny on it. -->
            <g>
              <path d="M-5.6 30.2V29.1Q-5.6 28.2-4.7 28.2H-2.5Q-1.6 28.2-1.6 29.1V30.2" stroke="oklch(0.32 0.04 50)" stroke-width="0.9" fill="none" />
              <rect x="-8" y="30" width="8.8" height="7" rx="1.3" fill="oklch(0.5 0.12 45)" stroke="oklch(0.34 0.07 45)" stroke-width="0.5" />
              <path d="M-5.8 30V37M-1.4 30V37" stroke="oklch(0.36 0.07 45)" stroke-width="0.7" />
              <circle cx="-3.6" cy="33.6" r="1.3" fill={GOLD} />
              <ellipse cx="-3.6" cy="37.3" rx="5" ry="0.8" fill="black" fill-opacity="0.18" />
            </g>
          {/if}
          <g bind:this={body} class="pivot body">
            <g bind:this={footL} class="pivot foot-l">
              <ellipse cx="11.6" cy="36.3" rx="3.3" ry="1.5" fill={ORANGE} />
            </g>
            <g bind:this={footR} class="pivot foot-r">
              <ellipse cx="20.4" cy="36.3" rx="3.3" ry="1.5" fill={ORANGE} />
            </g>
            <g bind:this={flipL} class="pivot flip-l">
              <path d="M6.6 20.4Q1.8 25 2.6 30.6Q3.4 31.5 4.4 30.5Q7 27.2 7.8 23Z" fill={BODY} stroke={EDGE} stroke-width="0.7" />
            </g>
            <g bind:this={flipR} class="pivot flip-r">
              <path d="M25.4 20.4Q30.2 25 29.4 30.6Q28.6 31.5 27.6 30.5Q25 27.2 24.2 23Z" fill={BODY} stroke={EDGE} stroke-width="0.7" />
            </g>
            <ellipse cx="16" cy="23" rx="10.6" ry="12.6" fill={BODY} stroke={EDGE} stroke-width="0.9" />
            <ellipse cx="10.4" cy="14.6" rx="2.2" ry="1.1" transform="rotate(-35 10.4 14.6)" fill="white" fill-opacity="0.2" />
            <ellipse cx="16" cy="27.6" rx="7.8" ry="8" fill={BELLY} />
            {#if happy}
              <g stroke={BELLY} stroke-width="1.3" stroke-linecap="round" fill="none">
                {#each EYES as e (e.x)}
                  <path d="M{e.x - 2} {e.y + 0.8}Q{e.x} {e.y - 1.9} {e.x + 2} {e.y + 0.8}" />
                {/each}
              </g>
            {:else}
              <g bind:this={eyes} class="pivot eyes">
                {#each EYES as e (e.x)}
                  <ellipse cx={e.x} cy={e.y} rx="2.3" ry="2.5" fill={BELLY} />
                {/each}
                <g bind:this={pupils}>
                  {#each EYES as e (e.x)}
                    <g class="pivot">
                      <circle cx={e.x} cy={e.y + 0.2} r="1.3" fill="#0d0f14" />
                      <circle cx={e.x - 0.45} cy={e.y - 0.35} r="0.45" fill="white" />
                    </g>
                  {/each}
                </g>
              </g>
            {/if}
            <path d="M14.4 20.6Q16 19.7 17.6 20.6Q17 22.6 16 23.2Q15 22.6 14.4 20.6Z" fill={ORANGE} stroke="oklch(0.6 0.15 50)" stroke-width="0.45" />
            <g bind:this={spray} fill="white">
              <circle cx="15" cy="23.6" r="0.5" opacity="0" />
              <circle cx="16" cy="24" r="0.6" opacity="0" />
              <circle cx="17" cy="23.6" r="0.5" opacity="0" />
            </g>
            <circle bind:this={noseFlake} cx="16.3" cy="20.3" r="0.9" fill="white" opacity="0" />
            {#if $newYear}
              <g bind:this={horn} class="pivot horn" style:transform="scaleX(0)">
                <path d="M17 22.2H28.4" stroke={GOLD} stroke-width="1.8" stroke-linecap="round" />
                <path d="M19.2 22.2H21M23 22.2H24.8M26.8 22.2H28.2" stroke={HAT} stroke-width="1.8" />
                <path d="M28.4 22.2Q30.8 22.2 30.8 20.6T29.2 19.2" stroke={GOLD} stroke-width="1.4" stroke-linecap="round" fill="none" />
              </g>
            {/if}
            <!-- The scarf: a band round the neck and a striped end hanging off it. -->
            <path d="M6.3 24.4Q16 28.6 25.7 24.4L25.5 27.1Q16 31.3 6.5 27.1Z" fill={SCARF} stroke="oklch(0.42 0.11 152)" stroke-width="0.5" />
            <g bind:this={tail} class="pivot tail">
              <path d="M20.4 27.4 21.8 34.6 24.6 34 23.4 26.8Z" fill={SCARF} stroke="oklch(0.42 0.11 152)" stroke-width="0.5" />
              <path d="M21 30.1 23.8 29.5M21.4 32 24.2 31.4" stroke={BELLY} stroke-width="0.7" />
              <path d="M22.2 34.6 22 35.6M23.2 34.4 23.1 35.4M24.2 34.1 24.2 35.1" stroke="oklch(0.42 0.11 152)" stroke-width="0.5" stroke-linecap="round" />
            </g>
            <g bind:this={shaken} fill={SNOW}>
              <circle cx="7" cy="13" r="0.7" opacity="0" />
              <circle cx="25" cy="13.5" r="0.6" opacity="0" />
              <circle cx="6" cy="17" r="0.5" opacity="0" />
              <circle cx="26" cy="18" r="0.7" opacity="0" />
            </g>
            <g bind:this={hat} class="pivot hat">
              <g transform="translate(0 -2)">
              {#if $kings}
                <path d="M9.6 12.8 8.6 5.4 12.8 8.6 16 3.4 19.2 8.6 23.4 5.4 22.4 12.8Z" fill="oklch(0.82 0.15 85)" stroke="oklch(0.58 0.11 70)" stroke-width="0.6" stroke-linejoin="round" />
                <circle cx="8.6" cy="5.4" r="0.9" fill="oklch(0.92 0.08 90)" />
                <circle cx="16" cy="3.4" r="0.9" fill="oklch(0.92 0.08 90)" />
                <circle cx="23.4" cy="5.4" r="0.9" fill="oklch(0.92 0.08 90)" />
                <circle cx="12.6" cy="10.8" r="0.95" fill="oklch(0.58 0.2 27)" />
                <circle cx="16" cy="10.5" r="0.95" fill="oklch(0.6 0.14 155)" />
                <circle cx="19.4" cy="10.8" r="0.95" fill="oklch(0.55 0.16 260)" />
              {:else if $newYear}
                <!-- New Year's Day: a striped party cone with a pompom. -->
                <path d="M10 12.6 17.4 0.6 22.4 12.6Q16.2 14.2 10 12.6Z" fill="oklch(0.6 0.16 265)" stroke="oklch(0.42 0.14 265)" stroke-width="0.5" stroke-linejoin="round" />
                <path d="M12.5 8.6Q16.6 9.8 20.7 8.6M14.9 4.6Q17.1 5.4 19.1 4.6" stroke={GOLD} stroke-width="1.1" fill="none" />
                <circle cx="13.8" cy="11.4" r="0.6" fill={BELLY} />
                <circle cx="18.6" cy="11.6" r="0.6" fill={BELLY} />
                <circle cx="16.4" cy="6.8" r="0.55" fill={BELLY} />
                <circle cx="17.4" cy="0.6" r="1.8" fill={GOLD} stroke="oklch(0.66 0.13 75)" stroke-width="0.4" />
              {:else}
                <path d="M8.8 12.8C9.2 5.6 14.6 1 21 1.6 25.4 2 28.4 5.6 29.4 10.2 27.2 8.2 25 7.6 23.2 8.4 23.8 9.6 24 10.8 23.8 12Z" fill={HAT} />
                <path d="M23.2 8.4C25 7.6 27.2 8.2 29.4 10.2 27.8 7 25.4 6.4 23.2 8.4Z" fill="oklch(0.46 0.17 25)" />
                <g bind:this={bobble} class="pivot bobble">
                  <circle cx="29.6" cy="11.6" r="2.5" fill={BELLY} stroke="oklch(0.82 0.02 90)" stroke-width="0.4" />
                </g>
                <path d="M7.6 12.4Q16 8.6 24.4 12.4Q24.9 14 24.3 15.4Q16 11.8 7.7 15.4Q7.1 14 7.6 12.4Z" fill={BELLY} stroke="oklch(0.82 0.02 90)" stroke-width="0.4" />
              {/if}
              </g>
            </g>
          </g>
        </svg>
      </div>
    </div>
  {/if}
</div>

<style>
  .penguin {
    overflow: visible;
  }
  .pivot {
    transform-box: view-box;
  }
  .body {
    transform-origin: 16px 37px;
  }
  .eyes {
    transform-origin: 16px 15.8px;
  }
  .hat {
    transform-origin: 16px 11px;
  }
  .bobble {
    transform-origin: 28.4px 9.6px;
  }
  .flip-l {
    transform-origin: 6.8px 21px;
  }
  .flip-r {
    transform-origin: 25.2px 21px;
  }
  .foot-l {
    transform-origin: 11.6px 36.3px;
  }
  .foot-r {
    transform-origin: 20.4px 36.3px;
  }
  .tail {
    transform-origin: 22px 27px;
  }
  .horn {
    transform-origin: 16.6px 22.2px;
  }
  .star {
    transform-box: fill-box;
    transform-origin: center;
  }
</style>
