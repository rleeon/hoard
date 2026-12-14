/**
 * Switches that turn the app's effects off one at a time, from the debug panel.
 *
 * Two Linux reports (#105 and one on Discord, both NVIDIA under KDE) describe
 * the whole window lagging once the game cards are up. On a machine that does
 * not lag, the webview still went from 5 % of a core at rest to 1.5 cores with
 * the pointer moving over the covers (23-11-2026). Nothing in the code says
 * which effect pays for that, so each one can be switched off live and the
 * difference read in `top`.
 *
 * Dev builds only: in a release nothing is injected and every switch reads on.
 */

import { writable } from "svelte/store";

import { DEBUG_TOOLS } from "./debug";

export const PERF_SWITCHES = [
  { key: "grain", label: "page grain (blend overlay)" },
  { key: "coverblur", label: "blurred cover backdrop" },
  { key: "covers", label: "cover images" },
  { key: "shadows", label: "shadows" },
  { key: "filters", label: "filters, backdrop blur" },
  { key: "motion", label: "transitions, animations" },
  { key: "glow", label: "pointer glow" },
  { key: "hoveranim", label: "icon hover moves" },
  { key: "tick", label: "dashboard 1 s clock" },
  { key: "refit", label: "dashboard card refit" },
  { key: "radius", label: "rounded corners" },
  { key: "offscreen", label: "painting offscreen cards (content-visibility)" },
  { key: "fewcards", label: "every card after the 60th" },
  { key: "fade", label: "bottom fade (mask on the scrolling pages)" },
] as const;

export type PerfSwitch = (typeof PERF_SWITCHES)[number]["key"];
type OffMap = Partial<Record<PerfSwitch, boolean>>;

const STORAGE_KEY = "hoard.debug.perf-off";

// `*::before` and `*::after` too: the grain and the glow live in pseudo-elements.
const ALL = (cls: string) =>
  `html.${cls} *, html.${cls} *::before, html.${cls} *::after`;

const CSS = `
html.perf-no-grain body::before { display: none !important; }
html.perf-no-coverblur img[data-cover-wash] { display: none !important; }
html.perf-no-covers [data-cover] img { display: none !important; }
${ALL("perf-no-shadows")} { box-shadow: none !important; text-shadow: none !important; }
${ALL("perf-no-filters")} { filter: none !important; backdrop-filter: none !important; -webkit-backdrop-filter: none !important; }
${ALL("perf-no-motion")} { transition: none !important; animation: none !important; }
html.perf-no-glow .glow::after { display: none !important; }
${ALL("perf-no-radius")} { border-radius: 0 !important; }
html.perf-no-offscreen [data-card] { content-visibility: auto; contain-intrinsic-size: auto 180px; }
html.perf-no-fewcards [data-card]:nth-child(n + 61) { display: none !important; }
html.perf-no-fade .cx-app .scroll { mask-image: none !important; -webkit-mask-image: none !important; }
`;

// A plain object next to the store so the hot paths (a `mousemove`, a resize)
// read a field instead of subscribing.
let off: OffMap = {};
export const perfOff = writable<OffMap>({});

export function perfIsOff(key: PerfSwitch): boolean {
  return off[key] === true;
}

/** How often each counted path ran, read by the panel once a second. A card
 *  refit that keeps firing with the window still would show up here. */
export const perfCounts: Record<string, number> = {};

export function perfCount(name: string): void {
  if (DEBUG_TOOLS) perfCounts[name] = (perfCounts[name] ?? 0) + 1;
}

function apply(next: OffMap): void {
  off = next;
  perfOff.set(next);
  for (const { key } of PERF_SWITCHES) {
    document.documentElement.classList.toggle(`perf-no-${key}`, next[key] === true);
  }
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* no storage: the switches just don't survive a reload */
  }
}

export function setPerfOff(key: PerfSwitch, value: boolean): void {
  if (!DEBUG_TOOLS) return;
  apply({ ...off, [key]: value });
}

export function setAllPerfOff(value: boolean): void {
  if (!DEBUG_TOOLS) return;
  apply(Object.fromEntries(PERF_SWITCHES.map(({ key }) => [key, value])));
}

export function initPerfSwitches(): void {
  if (!DEBUG_TOOLS) return;
  const style = document.createElement("style");
  style.dataset.debug = "perf";
  style.textContent = CSS;
  document.head.appendChild(style);
  let stored: OffMap = {};
  try {
    stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as OffMap;
  } catch {
    /* unreadable: start with everything on */
  }
  apply(stored);
}
