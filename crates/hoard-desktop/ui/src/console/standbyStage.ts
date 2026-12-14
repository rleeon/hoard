/**
 * The picture behind the page of a game with no art anywhere: the test card
 * its cover shows, laid out for a wide window. The lit screen with its glow on
 * the right, where a game's art usually has its subject, the grid edge to edge,
 * the corner targets in the window's corners, the ring, and the numbers and
 * lettering faint, since the cover beside it says them loud. Chosen 09-12 over
 * plain black, a small card and a green glow, and over the same card without
 * its words, at night, or up close.
 *
 * Painted once onto a canvas at the window's size and handed to the stage as a
 * picture, like any game's wide art. Its gradients and grid left in the page
 * would be painted again on every frame of a page switch, on the CPU on the
 * Linux machines whose WebKit has no GPU.
 */
import { CORNER, MIDDLE, NUMBER_FONT, NUMBERS, WORDS, type Shape } from "../lib/components/standbyShapes";

const INK = "#141a0c";
// Sizes are drawn in steps, so dragging the window's edge does not paint a
// new picture for every pixel of it; the stage scales the nearest to fit.
const STEP = 64;
const MAX = 2560;

let made: { size: string; url: Promise<string | null> } | null = null;

export function standbyStageUrl(): Promise<string | null> {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  let scale = dpr;
  const wide = window.innerWidth * scale;
  if (wide > MAX) scale *= MAX / wide;
  const w = Math.round((window.innerWidth * scale) / STEP) * STEP;
  const h = Math.round((window.innerHeight * scale) / STEP) * STEP;
  const size = `${w}x${h}`;
  if (made?.size !== size) made = { size, url: paint(w, h, scale).catch(() => null) };
  return made.url;
}

async function paint(w: number, h: number, k: number): Promise<string | null> {
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;

  // The lit screen: an ellipse 40 % of the width by 60 % of the height,
  // centred right of the middle, falling off to near black.
  const cx = 0.7 * w;
  const cy = 0.42 * h;
  const rx = 0.4 * w;
  const ry = 0.6 * h;
  ctx.save();
  ctx.translate(cx, cy);
  ctx.scale(1, ry / rx);
  const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, rx);
  glow.addColorStop(0, "#6f7b57");
  glow.addColorStop(0.38, "#4c5639");
  glow.addColorStop(0.7, "#262c1b");
  glow.addColorStop(1, "#0c0e08");
  ctx.fillStyle = glow;
  ctx.fillRect(-cx, (-cy * rx) / ry, w, (h * rx) / ry);
  ctx.restore();

  // The grid, one path so the crossings are not darker than the lines.
  ctx.globalAlpha = 0.24;
  ctx.fillStyle = INK;
  ctx.beginPath();
  for (let x = 0; x < w; x += 68 * k) ctx.rect(x, 0, 1.5 * k, h);
  for (let y = 0; y < h; y += 52 * k) ctx.rect(0, y, w, 1.5 * k);
  ctx.fill();

  const corner = 0.3 * h;
  for (const [x, y] of [
    [-0.02 * w, -0.03 * h],
    [1.02 * w - corner, -0.03 * h],
    [-0.02 * w, 1.03 * h - corner],
    [1.02 * w - corner, 1.03 * h - corner],
  ]) {
    shapes(ctx, CORNER, x, y, corner / 60, 0.7);
  }

  const side = 0.96 * h;
  const left = 0.7 * w - side / 2;
  const top = 0.02 * h;
  const strength = 0.8;
  const words = 0.35;
  shapes(ctx, MIDDLE, left, top, side / 200, strength);

  const family = getComputedStyle(document.documentElement).getPropertyValue("--font-sans").trim() || "sans-serif";
  await document.fonts.load(`${WORDS.weight} ${WORDS.size}px ${family}`).catch(() => {});
  ctx.save();
  ctx.translate(left, top);
  ctx.scale(side / 200, side / 200);
  ctx.fillStyle = INK;
  ctx.textAlign = "center";
  ctx.globalAlpha = Math.min(1, NUMBER_FONT.alpha * strength) * words;
  ctx.font = `${NUMBER_FONT.weight} ${NUMBER_FONT.size}px ${family}`;
  for (const at of NUMBERS) ctx.fillText(at.n, at.x, at.y);
  ctx.globalAlpha = Math.min(1, WORDS.alpha * strength) * words;
  ctx.font = `${WORDS.weight} ${WORDS.size}px ${family}`;
  // Squeezed or stretched to its width, as SVG's `textLength` does on the cover.
  ctx.translate(WORDS.x, WORDS.y);
  ctx.scale(WORDS.width / ctx.measureText(WORDS.text).width, 1);
  ctx.fillText(WORDS.text, 0, 0);
  ctx.restore();

  // Scanlines: one dark pixel row in three.
  ctx.globalAlpha = 1;
  ctx.fillStyle = "rgb(0 0 0 / 0.08)";
  for (let y = 0; y < h; y += 3 * k) ctx.fillRect(0, y, w, k);

  const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, "image/jpeg", 0.92));
  return blob ? URL.createObjectURL(blob) : null;
}

function shapes(ctx: CanvasRenderingContext2D, list: Shape[], x: number, y: number, scale: number, strength: number) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(scale, scale);
  ctx.strokeStyle = INK;
  ctx.fillStyle = INK;
  ctx.lineCap = "round";
  for (const s of list) {
    ctx.globalAlpha = Math.min(1, s.alpha * strength);
    const path = new Path2D(s.d);
    if (s.width) {
      ctx.lineWidth = s.width;
      ctx.stroke(path);
    } else {
      ctx.fill(path);
    }
  }
  ctx.restore();
}
