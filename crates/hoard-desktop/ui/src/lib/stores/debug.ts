/**
 * The dev panel's overrides (Ctrl+Shift+D, dev builds and test copies built
 * with `HOARD_DEBUG_TOOLS=1`, see `vite.config.ts`).
 *
 * A lot of what the UI has to get right only shows up in states nobody can
 * reproduce on demand: a quota at 80 %, an account at its device limit, a plan
 * that just expired. Waiting to fill 40 GB, or keeping four machines around, is
 * not a way to design a screen.
 *
 * So the account snapshot the UI reads can be shadowed. It shadows *the view*
 * and nothing else: no request is faked, no state is written, and the service
 * keeps doing exactly what it was doing. Wrong numbers on screen are the whole
 * point, which is why this never ships (`DEBUG_TOOLS` gates the panel and the
 * shortcut, and it is false in every build made for users).
 */

import { writable } from "svelte/store";

import { SWITCH_IN_MS, SWITCH_OUT_MS, SWITCH_WAIT_MS } from "../../console/switch";

import type { CloudAccount } from "./cloud";

/** Fields to paint over the real account, or `null` for "show reality". */
export const cloudOverrides = writable<Partial<CloudAccount> | null>(null);

/** Whether the panel itself is on screen. */
export const debugPanelOpen = writable(false);

/** True in a dev build and in a test copy built with `HOARD_DEBUG_TOOLS=1`.
 *  Kept as one exported constant so a component does not have to remember
 *  which env var it was. */
export const DEBUG_TOOLS = import.meta.env.DEV || import.meta.env.VITE_HOARD_DEBUG_TOOLS;

/** How many games the Collection shows, padded with doubles of the real ones
 *  (`padLibrary` in `console/collection/model.ts`); 0 is the library as it
 *  is. To try the grid with a thousand games on the user's own machine
 *  without one made-up save reaching the service. Kept across restarts, so a
 *  GPU-against-CPU run can reopen the app; read only in a debug build. */
const LIBRARY_KEY = "hoard-debug-library";
export const fakeLibrary = writable<number>(
  (() => {
    if (!DEBUG_TOOLS) return 0;
    try {
      return Number(localStorage.getItem(LIBRARY_KEY)) || 0;
    } catch {
      return 0;
    }
  })(),
);
export function setFakeLibrary(total: number): void {
  fakeLibrary.set(total);
  try {
    if (total > 0) localStorage.setItem(LIBRARY_KEY, String(total));
    else localStorage.removeItem(LIBRARY_KEY);
  } catch {
    /* private mode: it lasts the session */
  }
}

/** How the cover the eye is on is marked: the one the arrows are on, or the
 *  one under the pointer (`data-hot`, `Collection.svelte`). `blend` ships,
 *  chosen 13-12-2026: Apple TV's (no line, light on its corner) with mine's
 *  halo gliding from cover to cover and a shadow, grown to 120 %, the others
 *  55 % darker and a little see-through. `before` is what shipped until then;
 *  the rest stay to compare, tried from the debug panel. The three knobs,
 *  `scale` (how much it grows), `dim` (how dark the others go) and `fade` (how
 *  see-through they go), override the look's own; null keeps it. All of it
 *  goes on the root, read by `console.css` and the gliding frame. */
export type FocusLook = "blend" | "before" | "yours" | "mine" | "ps" | "xbox" | "switch" | "tv" | "deck";
export const FOCUS_LOOKS: FocusLook[] = ["blend", "before", "yours", "mine", "ps", "xbox", "switch", "tv", "deck"];
/** Each look's own values, as in `console.css` (`--fs`, `--dim`, `--fade`),
 *  for the panel to show before its knobs are touched. */
export const LOOK_SCALE: Record<FocusLook, number> = {
  blend: 1.2,
  before: 1.04,
  yours: 1.15,
  mine: 1.1,
  ps: 1.14,
  xbox: 1.05,
  switch: 1,
  tv: 1.1,
  deck: 1.08,
};
export const LOOK_DIM: Record<FocusLook, number> = {
  blend: 0.55,
  before: 0,
  yours: 0.55,
  mine: 0.3,
  ps: 0,
  xbox: 0,
  switch: 0,
  tv: 0,
  deck: 0,
};
export const LOOK_FADE: Record<FocusLook, number> = {
  blend: 0.2,
  before: 0,
  yours: 0,
  mine: 0,
  ps: 0,
  xbox: 0,
  switch: 0,
  tv: 0,
  deck: 0,
};
/** The looks drawn by one frame that glides from cover to cover. */
export const GLIDING_LOOKS: FocusLook[] = ["blend", "yours", "mine"];
export type NavTry = { look: FocusLook; scale: number | null; dim: number | null; fade: number | null };
const NAV_TRY_KEY = "hoard-debug-nav";
const NAV_TRY_NONE: NavTry = { look: "blend", scale: null, dim: null, fade: null };
const KNOBS = ["scale", "dim", "fade"] as const;
const KNOB_ATTR = { scale: "focusScale", dim: "focusDim", fade: "focusFade" } as const;
function putNavTry(t: NavTry): void {
  const root = document.documentElement;
  if (t.look === "blend") delete root.dataset.focusLook;
  else root.dataset.focusLook = t.look;
  for (const knob of KNOBS) {
    const v = t[knob];
    if (v == null) {
      root.style.removeProperty(`--focus-${knob}`);
      delete root.dataset[KNOB_ATTR[knob]];
    } else {
      root.style.setProperty(`--focus-${knob}`, String(v));
      root.dataset[KNOB_ATTR[knob]] = "";
    }
  }
}
export const navTry = writable<NavTry>(
  (() => {
    if (!DEBUG_TOOLS || typeof document === "undefined") return NAV_TRY_NONE;
    try {
      const saved = JSON.parse(localStorage.getItem(NAV_TRY_KEY) ?? "{}") as Partial<NavTry>;
      const num = (v: unknown) => (typeof v === "number" ? v : null);
      const t: NavTry = {
        // `now` was the name of what shipped before 13-12-2026.
        look: FOCUS_LOOKS.includes(saved.look as FocusLook)
          ? (saved.look as FocusLook)
          : (saved.look as string) === "now"
            ? "before"
            : "blend",
        scale: num(saved.scale),
        dim: num(saved.dim),
        fade: num(saved.fade),
      };
      putNavTry(t);
      return t;
    } catch {
      return NAV_TRY_NONE;
    }
  })(),
);
export function setNavTry(t: NavTry): void {
  // On the root first: the gliding frame measures the covers as the store moves.
  putNavTry(t);
  navTry.set(t);
  try {
    if (t.look === "blend" && t.scale == null && t.dim == null && t.fade == null) localStorage.removeItem(NAV_TRY_KEY);
    else localStorage.setItem(NAV_TRY_KEY, JSON.stringify(t));
  } catch {
    /* private mode: it lasts the session */
  }
}

/** Set from the panel to pop the "this computer wasn't linked" dialog without
 *  needing an account that is actually full. */
export const debugDeviceLimit = writable<{
  used: number;
  limit: number;
  plan: string;
} | null>(null);

/** Bumped from the panel to start the guided tour again from its first step. */
export const debugTourRequest = writable(0);

/** Bumped from the panel to open the 2.0 welcome window again, with every page. */
export const debugWelcomeRequest = writable(0);

/** Set from the panel to land the tour on one step, an index into its whole
 *  list; `TourOverlay` reads it and clears it. */
export const debugTourStep = writable<number | null>(null);

/** The update screen opened from the panel, in one of its three faces, with no
 *  update behind it: its buttons only close it (`UpdateGate.svelte`). */
export type GatePreview = "required" | "restart" | "installing";

/** The plan dialogs (thanks for Pro, the farewell) opened from the panel: the
 *  farewell's "archive these" then only closes it (`ProFarewellModal`). */
export const debugPlanPreview = writable(false);
export const debugUpdateGate = writable<GatePreview | null>(null);

/** Paints the account as scheduled for deletion, `days` from being purged. The
 *  screen's two buttons then only end the preview (`AccountDeletedModal`): the
 *  real ones would sign out, or ask the server to reactivate a live account. */
export function previewDeletedAccount(days: number): void {
  const now = Date.now();
  setOverrides({
    deleted_at: new Date(now).toISOString(),
    purges_at: new Date(now + days * 86_400_000).toISOString(),
  });
}

export function endDeletedPreview(): void {
  cloudOverrides.update(($o) => {
    if (!$o) return $o;
    const rest = { ...$o };
    delete rest.deleted_at;
    delete rest.purges_at;
    return Object.keys(rest).length ? rest : null;
  });
}

/** The wizard opened from the panel, to look at it with a session already in
 *  place. Its own buttons then only move between steps: no OAuth, no sign-in,
 *  and the last step does not rewrite the sync mode or autostart. The panel
 *  turns it off as soon as the route leaves `/onboarding`. */
export const wizardPreview = writable(false);

export function setOverrides(patch: Partial<CloudAccount>): void {
  cloudOverrides.update(($o) => ({ ...($o ?? {}), ...patch }));
}

export function clearOverrides(): void {
  cloudOverrides.set(null);
}

// ---- surfaces
// The four layers (`--surface-*` in app.css) plus the window's floor, tunable
// live from the panel: how black the ground is, how far each layer lifts off
// it, and the tint they all share. Kept in this browser's storage so a tuning
// survives a reload; the reset puts the stylesheet back in charge.
const SURFACES_KEY = "hoard-debug-surfaces";

export type SurfaceTune = {
  floor: number;
  panel: number;
  raised: number;
  pop: number;
  /** The left rail: how light its fill is, and how opaque. */
  sidebar: number;
  sidebarAlpha: number;
  hue: number;
  chroma: number;
};

export const SURFACE_DEFAULTS: SurfaceTune = {
  floor: 0,
  panel: 0.05,
  raised: 0.06,
  pop: 0.05,
  sidebar: 0,
  sidebarAlpha: 0,
  hue: 165,
  chroma: 0.006,
};

export const surfaceTune = writable<SurfaceTune | null>(null);

const SURFACE_PROPS = [
  "--surface-1",
  "--surface-2",
  "--surface-3",
  "--surface-hover",
  "--sidebar-from",
  "--sidebar-via",
  "--sidebar-to",
];

export function applySurfaces(t: SurfaceTune | null): void {
  const root = document.documentElement;
  surfaceTune.set(t);
  if (!t) {
    for (const k of SURFACE_PROPS) root.style.removeProperty(k);
    document.body.style.removeProperty("background-color");
    try {
      localStorage.removeItem(SURFACES_KEY);
    } catch {
      /* no storage, nothing to forget */
    }
    return;
  }
  const c = (l: number, a?: number) =>
    `oklch(${l.toFixed(3)} ${t.chroma.toFixed(3)} ${t.hue.toFixed(0)}${a === undefined ? "" : ` / ${a}%`})`;
  root.style.setProperty("--surface-1", c(t.panel, 62));
  root.style.setProperty("--surface-2", c(t.raised, 72));
  root.style.setProperty("--surface-3", c(t.pop));
  root.style.setProperty("--surface-hover", c(t.panel + 0.035, 55));
  // The rail keeps the shape of its fade (the stylesheet's 70 / 45 / 30 %, a
  // touch lighter at the bottom) and only moves where it sits.
  const rail = (l: number, share: number) =>
    `oklch(${l.toFixed(3)} ${t.chroma.toFixed(3)} ${t.hue.toFixed(0)} / ${(t.sidebarAlpha * share * 100).toFixed(0)}%)`;
  root.style.setProperty("--sidebar-from", rail(t.sidebar, 1));
  root.style.setProperty("--sidebar-via", rail(t.sidebar, 0.64));
  root.style.setProperty("--sidebar-to", rail(t.sidebar + 0.055, 0.43));
  document.body.style.setProperty("background-color", c(t.floor));
  try {
    localStorage.setItem(SURFACES_KEY, JSON.stringify(t));
  } catch {
    /* no storage: the tuning lasts until the reload */
  }
}

export function restoreSurfaces(): void {
  try {
    const raw = localStorage.getItem(SURFACES_KEY);
    if (raw) applySurfaces({ ...SURFACE_DEFAULTS, ...JSON.parse(raw) });
  } catch {
    /* unreadable: the stylesheet's values stand */
  }
}

// ---- type: how heavy the letters and the icons' strokes are

/** One icon's own stroke and size, in place of the ones for every icon;
 *  `null` follows those. */
export type IconTune = { stroke: number | null; size: number | null };

/** Letter weight and icon stroke and size, tuned live from the panel to
 *  choose them by eye (Dec 2026: "las letras más gorditas", and the same for
 *  the drawings).
 *
 *  `weight` is added to every weight on the page, so text, buttons and titles
 *  keep their distance from each other: +300 is what Bold does in a word
 *  processor, 400 to 700. Geist stops at 900, so past it `ink` draws an
 *  outline round every letter, the way a word processor fakes bold on a font
 *  with none.
 *
 *  `stroke` replaces every icon's stroke width and `size` scales them all
 *  (1 = their own); `null` stroke leaves each icon's own. `icons` holds the
 *  ones tuned apart, by Lucide name ("check", "cloud"). */
export type TypeTune = {
  weight: number;
  ink: number;
  stroke: number | null;
  size: number;
  icons: Record<string, IconTune>;
};

export const TYPE_DEFAULTS: TypeTune = { weight: 0, ink: 0, stroke: null, size: 1, icons: {} };

export function typeIsDefault(t: TypeTune): boolean {
  return (
    t.weight === 0 && t.ink === 0 && t.stroke === null && t.size === 1 && Object.keys(t.icons).length === 0
  );
}

export const typeTune = writable<TypeTune>(TYPE_DEFAULTS);

const TYPE_KEY = "hoard-debug-type";
const TAILWIND_WEIGHTS: [string, number][] = [
  ["--font-weight-normal", 400],
  ["--font-weight-medium", 500],
  ["--font-weight-semibold", 600],
  ["--font-weight-bold", 700],
];

// Each rule's weight as the stylesheet wrote it, so moving the knob back and
// forth never adds on top of what it added before.
const writtenWeight = new WeakMap<CSSStyleRule, string>();
let tuned: TypeTune = TYPE_DEFAULTS;
let watching: MutationObserver | null = null;

function weightValue(w: string): number | null {
  if (w === "normal") return 400;
  if (w === "bold") return 700;
  const n = Number(w);
  return Number.isFinite(n) ? n : null;
}

function reweigh(rules: CSSRuleList, add: number): void {
  for (const rule of Array.from(rules)) {
    if (rule instanceof CSSStyleRule) {
      let written = writtenWeight.get(rule);
      if (written === undefined) {
        written = rule.style.fontWeight;
        writtenWeight.set(rule, written);
      }
      const n = written ? weightValue(written) : null;
      if (n !== null) {
        const priority = rule.style.getPropertyPriority("font-weight");
        const value = add === 0 ? written : String(Math.max(1, Math.min(1000, n + add)));
        rule.style.setProperty("font-weight", value, priority);
      }
    }
    // Media blocks and nested rules hold weights of their own.
    if ("cssRules" in rule) reweigh((rule as CSSGroupingRule).cssRules, add);
  }
}

function paintType(t: TypeTune): void {
  for (const sheet of Array.from(document.styleSheets)) {
    try {
      reweigh(sheet.cssRules, t.weight);
    } catch {
      /* a sheet from elsewhere: not ours to read */
    }
  }
  const root = document.documentElement;
  for (const [name, base] of TAILWIND_WEIGHTS) {
    if (t.weight === 0) root.style.removeProperty(name);
    else root.style.setProperty(name, String(base + t.weight));
  }
  // Text with no weight of its own inherits this one.
  if (t.weight === 0) root.style.removeProperty("font-weight");
  else root.style.setProperty("font-weight", String(400 + t.weight));

  // A stylesheet property beats the `stroke-width` attribute each icon
  // carries, and the paths inside inherit it. `zoom` rather than `scale`
  // because it moves the layout too: a bigger check pushes its words aside
  // instead of drawing over them.
  const lines: string[] = [];
  const iconRule = (selector: string, stroke: number | null, size: number | null) => {
    const props: string[] = [];
    if (stroke !== null) props.push(`stroke-width: ${stroke}`);
    if (size !== null && size !== 1) props.push(`zoom: ${size}`);
    if (props.length > 0) lines.push(`${selector} { ${props.join("; ")}; }`);
  };
  iconRule("svg.lucide-icon", t.stroke, t.size);
  // Two classes outrank the one above, so one icon's own wins.
  for (const [name, own] of Object.entries(t.icons)) {
    iconRule(`svg.lucide-icon.lucide-${name}`, own.stroke, own.size);
  }
  // On every element, so each outline takes its own text's colour.
  if (t.ink > 0) lines.push(`*, *::before, *::after { -webkit-text-stroke: ${t.ink}px currentColor; }`);

  let sheet = document.getElementById("dbg-type");
  if (lines.length === 0) {
    sheet?.remove();
  } else {
    if (!sheet) {
      sheet = document.createElement("style");
      sheet.id = "dbg-type";
      document.head.appendChild(sheet);
    }
    // Only on a change: the watcher below hears every write here, and
    // writing the same text again would wake it every frame.
    const text = lines.join("\n");
    if (sheet.textContent !== text) sheet.textContent = text;
  }
}

/** Applies a tuning and keeps it across reloads, or `null` for the
 *  stylesheet's own weights and strokes. */
export function applyType(t: TypeTune | null): void {
  tuned = t ?? TYPE_DEFAULTS;
  typeTune.set(tuned);
  paintType(tuned);
  // Styles keep arriving: a section opened for the first time, a change the
  // dev server swaps in. Their rules get the same weight as the rest.
  if (!watching && tuned.weight !== 0) {
    let queued = false;
    watching = new MutationObserver(() => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => {
        queued = false;
        if (tuned.weight !== 0) paintType(tuned);
      });
    });
    watching.observe(document.head, { childList: true, subtree: true, characterData: true });
  }
  try {
    if (t) localStorage.setItem(TYPE_KEY, JSON.stringify(t));
    else localStorage.removeItem(TYPE_KEY);
  } catch {
    /* no storage: the tuning lasts until the reload */
  }
}

export function restoreType(): void {
  try {
    const raw = localStorage.getItem(TYPE_KEY);
    if (raw) applyType({ ...TYPE_DEFAULTS, ...JSON.parse(raw) } as TypeTune);
  } catch {
    /* unreadable: the stylesheet's values stand */
  }
}

// ---- stage

/** What Rust does to the picture behind the window (`make_stage` and
 *  `make_cover_stage` in `covers.rs`), field for field its `StageTune`.
 *  `knee` or `meanMax` at 1 leave that step out. */
export type StagePicture = {
  blurLeft: number;
  blurRight: number;
  splitFrom: number;
  splitTo: number;
  knee: number;
  ceiling: number;
  meanMax: number;
  saturation: number;
  exposure: number;
  coverBlur: number;
  coverSaturation: number;
};

/** The black over the picture (`.cx-stage::after` in `console.css`): from
 *  the left, `x0` at the edge through `x1` and `x2` to `x3` at `x3At` %
 *  across; from the bottom, `bottom` fading out `bottomReach` % up; from the
 *  top, the same; `deep` flat off the Collection; `y` where the picture sits. */
export type StageVeil = {
  x0: number;
  x1: number;
  x1At: number;
  x2: number;
  x2At: number;
  x3: number;
  x3At: number;
  bottom: number;
  bottomReach: number;
  top: number;
  topReach: number;
  deep: number;
  y: number;
};

/** How a new game comes on screen (`console/switch.ts`): its page and art
 *  stay for `wait` ms, fade out over `fadeOut` and back in over `fadeIn`. */
export type StageMotion = {
  wait: number;
  fadeOut: number;
  fadeIn: number;
};

/** What keeps the words and controls drawn on the picture readable
 *  (`console.css`): `base` is how opaque the dark base under every control
 *  is (`--smoke`), `halo` and `icon` scale the shadow round loose words and
 *  round the state's icon; 0 is none. What ships is the user's pick on
 *  light art (12-12-2026), in `STAGE_DEFAULTS`. */
export type StageLegible = {
  base: number;
  halo: number;
  icon: number;
};

/** One column's bottom fade (`console.css`): whole down to `from` design
 *  units above the window's bottom edge, gone at `to`, with `rest` of it left
 *  under that (0 is nothing, 1 no fade). */
export type FadeSide = {
  from: number;
  to: number;
  rest: number;
};

/** The bottom fade of the two columns that scroll: `left` is the covers (and
 *  Settings' list), `right` the page beside them. They ship the same, so the
 *  two fade at one height, at the numbers the user sent from the panel
 *  (12-12-2026). */
export type StageFade = {
  left: FadeSide;
  right: FadeSide;
};

export type StageTune = {
  picture: StagePicture;
  veil: StageVeil;
  motion: StageMotion;
  legible: StageLegible;
  fade: StageFade;
};

/** What the app ships: the constants in `covers.rs` and `console.css`. The
 *  art as it comes, sharp and at its own brightness, dark only at the top
 *  under the bar. The left and the bottom were dark too until 11-12-2026;
 *  their stops sit at 0 % so the sliders can still bring them back. */
export const STAGE_DEFAULTS: StageTune = {
  picture: {
    blurLeft: 0,
    blurRight: 0,
    splitFrom: 0.3,
    splitTo: 0.45,
    knee: 1,
    ceiling: 1,
    meanMax: 1,
    saturation: 1,
    exposure: 1,
    coverBlur: 60,
    coverSaturation: 1.2,
  },
  veil: {
    x0: 0.8,
    x1: 0.53,
    x1At: 0,
    x2: 0.32,
    x2At: 0,
    x3: 0,
    x3At: 0,
    bottom: 0,
    bottomReach: 60,
    top: 0.8,
    topReach: 20,
    deep: 0.78,
    y: 30,
  },
  motion: {
    wait: SWITCH_WAIT_MS,
    fadeOut: SWITCH_OUT_MS,
    fadeIn: SWITCH_IN_MS,
  },
  legible: {
    base: 0.8,
    halo: 2,
    icon: 0.5,
  },
  fade: {
    left: { from: 130, to: 24, rest: 0 },
    right: { from: 130, to: 24, rest: 0 },
  },
};

/** Ways to try the readability without moving each slider: a lighter and a
 *  stronger take on what ships, and none at all (no base, no shadows) to see
 *  what the art does to the words with nothing helping them. */
export const LEGIBLE_PRESETS: [string, StageLegible][] = [
  ["now", STAGE_DEFAULTS.legible],
  ["lighter", { base: 0.65, halo: 1.3, icon: 0.3 }],
  ["stronger", { base: 0.9, halo: 2.6, icon: 0.8 }],
  ["none", { base: 0, halo: 0, icon: 0 }],
];

/** Starting points for one fade: shorter, longer, and none (the column
 *  whole to the edge, under Sync and Automatic). */
export const FADE_PRESETS: [string, FadeSide][] = [
  ["now", STAGE_DEFAULTS.fade.left],
  ["short", { from: 100, to: 56, rest: 0 }],
  ["long", { from: 260, to: 80, rest: 0 }],
  ["none", { from: 0, to: 0, rest: 1 }],
];

/** The look until 08-12-2026: the art softened and its highlights rolled off,
 *  under veils dark all across. Kept to compare against. */
export const STAGE_SOFT: StageTune = {
  picture: {
    ...STAGE_DEFAULTS.picture,
    blurLeft: 8,
    blurRight: 1.6,
    knee: 0.15,
    ceiling: 0.26,
    meanMax: 0.1,
  },
  veil: {
    x0: 0.84,
    x1: 0.68,
    x1At: 20,
    x2: 0.52,
    x2At: 34,
    x3: 0.48,
    x3At: 100,
    bottom: 0.4,
    bottomReach: 40,
    top: 0,
    topReach: 20,
    deep: 0.78,
    y: 30,
  },
  motion: STAGE_DEFAULTS.motion,
  legible: STAGE_DEFAULTS.legible,
  fade: STAGE_DEFAULTS.fade,
};

/** Halfway: a touch of softness and of the roll-off, veils that thin out. */
export const STAGE_MIDDLE: StageTune = {
  picture: {
    ...STAGE_DEFAULTS.picture,
    blurLeft: 2,
    blurRight: 0.6,
    knee: 0.3,
    ceiling: 0.55,
    meanMax: 0.2,
  },
  veil: {
    x0: 0.85,
    x1: 0.62,
    x1At: 20,
    x2: 0.36,
    x2At: 40,
    x3: 0.14,
    x3At: 70,
    bottom: 0.75,
    bottomReach: 50,
    top: 0.5,
    topReach: 18,
    deep: 0.78,
    y: 30,
  },
  motion: STAGE_DEFAULTS.motion,
  legible: STAGE_DEFAULTS.legible,
  fade: STAGE_DEFAULTS.fade,
};

export const stageTune = writable<StageTune>(STAGE_DEFAULTS);

const STAGE_KEY = "hoard-debug-stage";
const MOTION_PROPS: Record<keyof StageMotion, string> = {
  wait: "--switch-wait",
  fadeOut: "--switch-out",
  fadeIn: "--switch-in",
};
const LEGIBLE_PROPS: Record<keyof StageLegible, string> = {
  base: "--legible-base",
  halo: "--legible-halo",
  icon: "--legible-icon",
};
const FADE_KEYS: (keyof FadeSide)[] = ["from", "to", "rest"];
const VEIL_PROPS: Record<keyof StageVeil, [string, string]> = {
  x0: ["--veil-x0", ""],
  x1: ["--veil-x1", ""],
  x1At: ["--veil-x1-at", "%"],
  x2: ["--veil-x2", ""],
  x2At: ["--veil-x2-at", "%"],
  x3: ["--veil-x3", ""],
  x3At: ["--veil-x3-at", "%"],
  bottom: ["--veil-bottom", ""],
  bottomReach: ["--veil-bottom-reach", "%"],
  top: ["--veil-top", ""],
  topReach: ["--veil-top-reach", "%"],
  deep: ["--veil-deep", ""],
  y: ["--stage-y", "%"],
};

export function sameStage(a: StageTune, b: StageTune): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Whether the picture is the one Rust makes by default (then the page asks
 *  for the copy on disk, not a live one). */
export function stagePictureIsDefault(t: StageTune): boolean {
  return JSON.stringify(t.picture) === JSON.stringify(STAGE_DEFAULTS.picture);
}

/** The veil goes in as custom properties on the root; the picture is asked
 *  of Rust by `Stage.svelte` with these numbers. `null` puts both back. */
export function applyStage(t: StageTune | null): void {
  const next = t ?? STAGE_DEFAULTS;
  stageTune.set(next);
  const root = document.documentElement.style;
  for (const [k, [prop, unit]] of Object.entries(VEIL_PROPS) as [keyof StageVeil, [string, string]][]) {
    if (t && t.veil[k] !== STAGE_DEFAULTS.veil[k]) root.setProperty(prop, `${t.veil[k]}${unit}`);
    else root.removeProperty(prop);
  }
  const { deep: _d, y: _y, ...over } = VEIL_PROPS;
  const veiled = Object.values(over).some(([prop]) => root.getPropertyValue(prop) !== "");
  document.documentElement.toggleAttribute("data-stage-veil", veiled);
  for (const [k, prop] of Object.entries(MOTION_PROPS) as [keyof StageMotion, string][]) {
    if (t && t.motion[k] !== STAGE_DEFAULTS.motion[k]) root.setProperty(prop, `${t.motion[k]}ms`);
    else root.removeProperty(prop);
  }
  for (const [k, prop] of Object.entries(LEGIBLE_PROPS) as [keyof StageLegible, string][]) {
    if (t && t.legible[k] !== STAGE_DEFAULTS.legible[k]) root.setProperty(prop, String(t.legible[k]));
    else root.removeProperty(prop);
  }
  for (const side of ["left", "right"] as const) {
    for (const k of FADE_KEYS) {
      const prop = `--fade-${side}-${k}`;
      if (t && t.fade[side][k] !== STAGE_DEFAULTS.fade[side][k]) root.setProperty(prop, String(t.fade[side][k]));
      else root.removeProperty(prop);
    }
  }
  try {
    if (!t || sameStage(t, STAGE_DEFAULTS)) localStorage.removeItem(STAGE_KEY);
    else localStorage.setItem(STAGE_KEY, JSON.stringify(t));
  } catch {
    /* private mode: the tune lasts the session */
  }
}

export function restoreStage(): void {
  try {
    const saved = localStorage.getItem(STAGE_KEY);
    if (!saved) return;
    const t = JSON.parse(saved) as Partial<StageTune>;
    applyStage({
      picture: { ...STAGE_DEFAULTS.picture, ...t.picture },
      veil: { ...STAGE_DEFAULTS.veil, ...t.veil },
      motion: { ...STAGE_DEFAULTS.motion, ...t.motion },
      legible: { ...STAGE_DEFAULTS.legible, ...t.legible },
      fade: {
        left: { ...STAGE_DEFAULTS.fade.left, ...t.fade?.left },
        right: { ...STAGE_DEFAULTS.fade.right, ...t.fade?.right },
      },
    });
  } catch {
    /* a broken entry is the defaults */
  }
}
