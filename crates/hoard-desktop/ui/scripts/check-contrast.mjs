#!/usr/bin/env node
// Measures how well every word on a game's page stands out from what is
// behind it, over the browser preview (`src/console/dev/mock.ts`), and exits
// 1 when one is close to invisible. Written after the buttons, the tabs and
// the facts under a game's name vanished on light art (Plan B: Terraform's
// sky, the cream of Civilization VII; Dec 2026) and nobody saw it until it
// was on a real screen.
//
//   HOARD_MOCK_COVERS=http://127.0.0.1:8766 pnpm dev   (in another shell)
//   pnpm check:contrast [--games a,b] [--no-veil] [--css "<rules>"] [--shots dir]
//
// `--no-veil` takes the dark band off the top too, `--css` adds rules before
// measuring (to try a change, or to put back an old look and see it fail).
//
// Without `HOARD_MOCK_COVERS` there is no art behind anything and every
// page passes, which proves nothing: the script says so and exits 2.
//
// How a word is measured: the page is shot twice, as it is and with every
// letter made transparent. Shadows, halos and the bases under the buttons
// stay in the second shot, so it is exactly what the letters sit on. Where
// the two differ most is the core of each letter; the contrast there is the
// WCAG ratio between the letter's own pixel and the one under it. A word's
// score is the 10th percentile of its letters' pixels, so one dark corner
// does not save a word that is lost over the rest.
//
// Below 3 is a failure (close to invisible), below the WCAG minimum (4.5,
// or 3 for large text) a warning. Disabled controls are left out: they are
// meant to be faint.

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : fallback;
};
const URL_ = opt("url", "http://localhost:1420/?mock#/collection");
// Light art first: these are the ones that hid the page.
const GAMES = opt("games", "plan-b-terraform,sid-meier-s-civilization-vii,hollow-knight").split(",");
const NO_VEIL = args.includes("--no-veil");
const EXTRA_CSS = opt("css", "");
const SHOTS = opt("shots", null);
const CHROME = process.env.CHROME ?? "google-chrome";
const W = 1600;
const H = 1000;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- a headless Chrome of our own, removed on exit
const port = 9300 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), "hoard-contrast-"));
const chrome = spawn(
  CHROME,
  ["--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--no-first-run", `--window-size=${W},${H}`, "about:blank"],
  { stdio: "ignore" },
);
const cleanUp = () => {
  try {
    chrome.kill("SIGKILL");
  } catch {}
  try {
    rmSync(profile, { recursive: true, force: true });
  } catch {}
};
process.on("exit", cleanUp);
setTimeout(() => {
  console.error("timed out");
  process.exit(2);
}, 300_000).unref();

let target;
for (let i = 0; i < 120 && !target; i++) {
  await sleep(250);
  try {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    target = list.find((t) => t.type === "page");
  } catch {}
}
if (!target) {
  console.error(`could not start ${CHROME}`);
  process.exit(2);
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let seq = 0;
const pending = new Map();
ws.addEventListener("message", (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m);
    pending.delete(m.id);
  }
});
const send = (method, params = {}) =>
  new Promise((r) => {
    const id = ++seq;
    pending.set(id, r);
    ws.send(JSON.stringify({ id, method, params }));
  });
const evaluate = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails).slice(0, 500));
  return r.result?.result?.value;
};
const shot = async () => (await send("Page.captureScreenshot", { format: "png" })).result.data;

await send("Page.enable");
await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 1, mobile: false });
await send("Page.navigate", { url: URL_ });
await sleep(7000);

// ---- in the page: mark the words, then score them from the two shots
const MARK = `(() => {
  document.querySelectorAll('[data-ck]').forEach((e) => e.removeAttribute('data-ck'));
  const app = document.querySelector('.cx-app');
  if (!app) return [];
  const walker = document.createTreeWalker(app, NodeFilter.SHOW_TEXT);
  const found = new Map();
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (!n.textContent.trim()) continue;
    const el = n.parentElement;
    if (!el || el.closest(':disabled, [aria-disabled="true"], .soon, [inert], svg')) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility !== 'visible') continue;
    let faded = false;
    for (let a = el; a; a = a.parentElement) if (getComputedStyle(a).opacity === '0') { faded = true; break; }
    if (faded) continue;
    const range = document.createRange();
    range.selectNodeContents(n);
    // Only lines that are mostly on screen: one cut off by the window's
    // edge shows a sliver of its letters and would read as invisible.
    let rects = [...range.getClientRects()]
      .map((r) => ({ x: Math.max(0, r.x), y: Math.max(0, r.y), r: Math.min(${W}, r.right), b: Math.min(${H}, r.bottom), h: r.height, w: r.width }))
      .filter((r) => r.r - r.x > 2 && r.b - r.y > 0.6 * r.h && r.r - r.x > 0.6 * Math.min(r.w, 40));
    // The pages fade out above the window's bottom edge (\`console.css\`,
    // \`--fade-from\`): a line in the fade is dimmed on purpose and reads once
    // scrolled up, so it counts as off screen. The fade's height comes from
    // the scroller's own mask, \`calc(100% - <from>px)\`.
    const pane = el.closest('.scroll');
    if (pane) {
      const pcs = getComputedStyle(pane);
      const m = /calc\\(100% - ([\\d.]+)px\\)/.exec(pcs.maskImage || pcs.webkitMaskImage || '');
      if (m) {
        const fadeTop = pane.getBoundingClientRect().bottom - parseFloat(m[1]);
        rects = rects.filter((r) => r.b <= fadeTop);
      }
    }
    if (!rects.length) continue;
    // What sits on top at the middle of the words must be them: a word under
    // the dock or a dialog is not on screen.
    const r0 = rects[0];
    const top = document.elementFromPoint((r0.x + r0.r) / 2, (r0.y + r0.b) / 2);
    if (!top || !(top === el || el.contains(top) || top.contains(el))) continue;
    let rec = found.get(el);
    if (!rec) {
      const px = parseFloat(cs.fontSize);
      const bold = parseInt(cs.fontWeight, 10) >= 700;
      rec = { i: found.size, text: '', rects: [], large: px >= 24 || (px >= 18.66 && bold), where: el.className && typeof el.className === 'string' ? el.className.split(' ')[0] : el.tagName.toLowerCase() };
      found.set(el, rec);
      el.setAttribute('data-ck', String(rec.i));
    }
    rec.text += n.textContent.trim() + ' ';
    rec.rects.push(...rects);
  }
  return [...found.values()].map((r) => ({ ...r, text: r.text.trim().slice(0, 48) }));
})()`;

const HIDE = `(() => {
  const s = document.createElement('style');
  s.id = 'ck-hide';
  s.textContent = '[data-ck] { color: transparent !important; -webkit-text-fill-color: transparent !important; caret-color: transparent !important; }';
  document.head.append(s);
})()`;
const SHOW = `document.getElementById('ck-hide')?.remove()`;

const score = (a, b, words) => `(async () => {
  const load = (d) => new Promise((ok) => { const im = new Image(); im.onload = () => ok(im); im.src = 'data:image/png;base64,' + d; });
  const [ia, ib] = await Promise.all([load(${JSON.stringify(a)}), load(${JSON.stringify(b)})]);
  const px = (im) => { const c = new OffscreenCanvas(${W}, ${H}); const g = c.getContext('2d'); g.drawImage(im, 0, 0); return g.getImageData(0, 0, ${W}, ${H}).data; };
  const A = px(ia), B = px(ib);
  const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const lum = (d, k) => 0.2126 * lin(d[k]) + 0.7152 * lin(d[k + 1]) + 0.0722 * lin(d[k + 2]);
  const words = ${JSON.stringify(words)};
  return words.map((w) => {
    const diffs = [];
    for (const r of w.rects) {
      for (let y = Math.floor(r.y); y < Math.ceil(r.b); y++) {
        for (let x = Math.floor(r.x); x < Math.ceil(r.r); x++) {
          const k = (y * ${W} + x) * 4;
          const la = lum(A, k), lb = lum(B, k);
          diffs.push([Math.abs(la - lb), la, lb]);
        }
      }
    }
    const peak = diffs.reduce((m, d) => Math.max(m, d[0]), 0);
    // Nothing changed when the letters went: they were already invisible.
    if (peak < 0.01) return { i: w.i, ratio: 1, pixels: 0 };
    const core = diffs.filter((d) => d[0] >= peak * 0.6);
    const ratios = core.map(([, la, lb]) => (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)).sort((p, q) => p - q);
    return { i: w.i, ratio: ratios[Math.floor(ratios.length * 0.1)], pixels: core.length };
  });
})()`;

// ---- does the preview have art at all?
const hasArt = await evaluate(`(() => { const img = document.querySelector('.cx-stage img'); return !!(img && img.naturalWidth > 0); })()`);
if (!hasArt) {
  console.error("No art behind the page: start Vite with HOARD_MOCK_COVERS (see the top of this file).");
  process.exit(2);
}
if (NO_VEIL) await evaluate(`document.documentElement.style.setProperty('--veil-top', '0')`);
if (EXTRA_CSS)
  await evaluate(`(() => { const s = document.createElement('style'); s.textContent = ${JSON.stringify(EXTRA_CSS)}; document.head.append(s); })()`);
if (SHOTS) mkdirSync(SHOTS, { recursive: true });

// One line per word and game, with its worst tab: the name and the buttons
// are on every tab and would otherwise be listed five times.
const worst = new Map();
const missing = [];
for (const slug of GAMES) {
  const opened = await evaluate(`(() => { const t = document.querySelector('.cx-grid [data-tile][data-slug="${slug}"]'); if (!t) return false; t.scrollIntoView({ block: 'center' }); t.click(); return true; })()`);
  if (!opened) {
    missing.push(slug);
    continue;
  }
  await sleep(2500);
  const tabs = await evaluate(`document.querySelectorAll('.cx-dt').length`);
  for (let t = 0; t < Math.max(1, tabs); t++) {
    if (tabs) {
      await evaluate(`document.querySelectorAll('.cx-dt')[${t}].click()`);
      await sleep(1200);
    }
    // The pointer off to a corner: nothing hovered, no tooltip.
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: W - 2, y: H / 2 });
    await sleep(300);
    const tab = tabs ? await evaluate(`document.querySelectorAll('.cx-dt')[${t}].textContent.trim()`) : "-";
    const words = await evaluate(MARK);
    const a = await shot();
    await evaluate(HIDE);
    await sleep(150);
    const b = await shot();
    await evaluate(SHOW);
    if (SHOTS) writeFileSync(join(SHOTS, `${slug}-${t}.png`), Buffer.from(a, "base64"));
    const scores = await evaluate(score(a, b, words));
    for (const s of scores) {
      const w = words[s.i];
      const key = `${slug}|${w.where}|${w.text}`;
      const was = worst.get(key);
      if (!was || s.ratio < was.ratio) worst.set(key, { ratio: s.ratio, large: w.large, slug, tab, where: w.where, text: w.text });
    }
  }
}

let failures = 0;
let warnings = 0;
const rows = [...worst.values()].sort((p, q) => p.ratio - q.ratio);
for (const r of rows) {
  const level = r.ratio < 3 ? "FAIL" : r.ratio < (r.large ? 3 : 4.5) ? "warn" : null;
  if (!level) continue;
  if (level === "FAIL") failures++;
  else warnings++;
  console.log(`${level}  ${r.ratio.toFixed(2).padStart(5)}  ${r.slug} / ${r.tab}  .${r.where}  "${r.text}"`);
}
for (const m of missing) console.log(`${m}: not in the preview`);
console.log(`\n${rows.length} words measured: ${failures} close to invisible, ${warnings} under the WCAG minimum`);
process.exit(failures > 0 ? 1 : 0);
