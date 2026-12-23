/**
 * Drawing the Hoard-Wrapped shareable card.
 *
 * The card is painted on a `<canvas>` and that same canvas is both what shows on
 * screen and what gets saved to the gallery: one layout, zero divergence between the
 * preview and the picture. The alternative (laying it out in HTML and drawing it
 * again here to export) is two designs that drift apart the moment somebody touches
 * one.
 *
 * Everything is drawn in a logical 1200×675 space (16:9, the ratio the social
 * networks preview) and scaled with `ctx.scale`, so the same code serves the view
 * and the PNG that gets saved.
 *
 * The look is "the game's colour", his pick of four (23-12-2026): one flat colour
 * taken from the most-played game's cover, the hours in dark ink as large as the
 * column allows, and the cover itself filling the right edge from top to bottom.
 * No fades, no blurs, no rounded boxes: the look before this one faded a blur into
 * black, and half the picture read as having no background at all.
 *
 * Mind the images: the export's `toDataURL` fails when the canvas is tainted, and
 * that happens the moment you draw a remote image without CORS. That is why the
 * local picture (bytes Rust gives us, our own blob) and the covers (likewise) are
 * safe, while the Cloud account's avatar is a Google URL that may or may not answer
 * with CORS. `renderToPng` accounts for it: if the export blows up, it draws again
 * without the remote avatar.
 */
import { byteUnits } from "../utils/format";


export type CardStat = { label: string; value: string };

/** Lightness, chroma and hue (degrees), as `oklch()` takes them. */
export type Oklch = [number, number, number];

export type CardData = {
  name: string;
  /** The local picture, or the account's. `null` draws no picture at all: a
   *  letter standing in for a face was asked to go (13-12-2026). */
  avatar: HTMLImageElement | null;
  /** `null` when the user took the phrase off the card. */
  quote: string | null;
  /** "2026", "Last 7 days" and so on, already translated. */
  rangeLabel: string;
  /** The range's hours, the card's big number, and its unit ("hours"). */
  hours: string;
  hoursUnit: string;
  /** The small facts along the bottom. */
  stats: CardStat[];
  topGame: {
    label: string;
    /** "Most played: X, 109 h", for the name as short as it had to be cut. */
    line: (name: string) => string;
    cover: HTMLImageElement | null;
  } | null;
  /** The card's colour; its ink is worked out from it. */
  colour: Oklch;
};

export const CARD_W = 1200;
export const CARD_H = 675;

const FONT = '"Geist Sans", ui-sans-serif, system-ui, sans-serif';

// ---- colour
// The canvas gets plain sRGB rather than `oklch()` strings: older WebKitGTK
// builds ignore a fillStyle they cannot parse and silently keep the previous
// colour.

function toLinear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function fromLinear(c: number): number {
  const v = c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
  return Math.min(1, Math.max(0, v));
}

function rgbToOklch(red: number, green: number, blue: number): Oklch {
  const r = toLinear(red / 255);
  const g = toLinear(green / 255);
  const b = toLinear(blue / 255);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [L, Math.hypot(A, B), degrees(A, B)];
}

const degrees = (x: number, y: number) => ((Math.atan2(y, x) * 180) / Math.PI + 360) % 360;

export function cssRgb([L, C, H]: Oklch): string {
  const h = (H * Math.PI) / 180;
  const A = C * Math.cos(h);
  const B = C * Math.sin(h);
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  const [r, g, b] = [
    fromLinear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    fromLinear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    fromLinear(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ].map((v) => Math.round(v * 255));
  return `rgb(${r},${g},${b})`;
}

/** The card in one of the gems, or for a game with no cover. */
export function gemColour(hue: number): Oklch {
  return [0.78, 0.15, hue];
}

/** A cover with no colour to speak of (black and white, sepia): light grey. */
const GREY: Oklch = [0.82, 0.01, 160];

/** Hues are told apart in steps of this many degrees. */
const STEP = 15;

/**
 * The colour a cover is remembered by, from its pixels (RGBA, a small copy is
 * enough): the hue there is most of, counting a vivid pixel for more than a dull
 * one. The plain average of a cover is brown nearly every time.
 *
 * What comes back is always light enough for dark words: the lightness is kept
 * between 0.66 and 0.88, where the ink reads at 5:1 or more.
 */
export function vividColour(pixels: ArrayLike<number>): Oklch {
  const bins = Array.from({ length: 360 / STEP }, () => ({ w: 0, l: 0, c: 0, x: 0, y: 0 }));
  let vivid = 0;
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    const [l, c, h] = rgbToOklch(pixels[i], pixels[i + 1], pixels[i + 2]);
    if (c < 0.045 || l < 0.22) continue;
    vivid += 1;
    const w = c * c * l;
    const bin = bins[Math.floor(h / STEP) % bins.length];
    bin.w += w;
    bin.l += l * w;
    bin.c += c * w;
    bin.x += Math.cos((h * Math.PI) / 180) * w;
    bin.y += Math.sin((h * Math.PI) / 180) * w;
  }
  // A handful of coloured specks is compression, not the cover's colour.
  if (vivid * 4 < pixels.length * 0.015) return GREY;
  // Half of each neighbour counts too: a hue on the edge between two steps
  // would lose to a lesser one that falls in the middle of its own.
  const near = (i: number) => bins[(i + bins.length) % bins.length].w;
  const score = (i: number) => bins[i].w + (near(i - 1) + near(i + 1)) / 2;
  const best = bins.reduce((top, _, i) => (score(i) > score(top) ? i : top), 0);
  const { w, l, c, x, y } = bins[best];
  if (w <= 0) return GREY;
  return [
    Math.min(0.88, Math.max(0.66, l / w + 0.05)),
    Math.min(0.2, Math.max(0.125, (c / w) * 1.2)),
    degrees(x, y),
  ];
}

/** `vividColour` of a cover already loaded. `null` when its pixels cannot be
 *  read. */
export function coverColour(cover: HTMLImageElement): Oklch | null {
  const c = document.createElement("canvas");
  c.width = 48;
  c.height = 72;
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  try {
    ctx.drawImage(cover, 0, 0, c.width, c.height);
    return vividColour(ctx.getImageData(0, 0, c.width, c.height).data);
  } catch {
    return null;
  }
}

// ---- text

/** Splits a text into at most `maxLines` lines that fit `maxWidth`. The last one is
 *  trimmed with an ellipsis when it still overflows. */
function wrap(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
  maxLines: number,
): string[] {
  const fits = (s: string) => ctx.measureText(s).width <= maxWidth;
  const lines: string[] = [];
  let line = "";
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const longer = line ? `${line} ${word}` : word;
    if (fits(longer)) {
      line = longer;
      continue;
    }
    if (line) lines.push(line);
    // Japanese and Chinese do not separate on spaces: a "word" that does not
    // fit a line by itself is cut by characters.
    line = "";
    for (const ch of word) {
      if (line && !fits(line + ch)) {
        lines.push(line);
        line = "";
      }
      line += ch;
    }
  }
  if (line) lines.push(line);
  if (lines.length <= maxLines) return lines;
  // The words that did not fit are gone, so the last line says so.
  const kept = lines.slice(0, maxLines);
  let last = kept[maxLines - 1];
  while (last.length > 1 && !fits(`${last}…`)) last = last.slice(0, -1);
  kept[maxLines - 1] = `${last.trimEnd()}…`;
  return kept;
}

/** The text as `draw` lays it out, shortened until it fits the width. */
function ellipsize(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
  draw: (s: string) => string = (s) => s,
): string {
  if (ctx.measureText(draw(text)).width <= maxWidth) return draw(text);
  let s = text;
  while (s.length > 1 && ctx.measureText(draw(`${s}…`)).width > maxWidth) s = s.slice(0, -1);
  return draw(`${s.trimEnd()}…`);
}

// ---- pictures

/** Draws `img` over the box, filling it and cropping the long side. */
function fill(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  x: number,
  y: number,
  w: number,
  h: number,
): void {
  const scale = Math.max(w / img.width, h / img.height);
  const dw = img.width * scale;
  const dh = img.height * scale;
  ctx.drawImage(img, x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
}

function drawAvatar(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement,
  cx: number,
  cy: number,
  r: number,
): void {
  ctx.save();
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.closePath();
  ctx.clip();
  fill(ctx, img, cx - r, cy - r, r * 2, r * 2);
  ctx.restore();
}

// ---- the card

/** A size on the card: whole, rounded down and in GB however many there are.
 *  "279,5 GB" did not fit its column, and a picture to show needs no tenths. */
export function cardSize(bytes: number): string {
  const units = byteUnits().slice(0, 4);
  let value = Math.max(0, bytes || 0);
  let i = 0;
  for (; value >= 1024 && i < units.length - 1; i++) value /= 1024;
  return `${Math.floor(value)} ${units[i]}`;
}

/** Where each column of `widths` starts in `total`: evenly, as long as each
 *  one fits its share; otherwise with the same gap between all of them. */
export function factColumns(widths: number[], total: number): number[] {
  const share = total / Math.max(1, widths.length);
  if (widths.every((w) => w <= share - 16)) return widths.map((_, i) => share * i);
  const gap = (total - widths.reduce((a, w) => a + w, 0)) / Math.max(1, widths.length - 1);
  let x = 0;
  return widths.map((w) => {
    const at = x;
    x += w + gap;
    return at;
  });
}

/** The left margin, and the cover's strip on the right: its own 2:3 shape at
 *  the card's full height. */
const LEFT = 56;
const COVER_W = 450;
/** Between the words and the cover. */
const GUTTER = 44;

/**
 * Paints the whole card into the given context, in logical 1200×675 coordinates.
 * The caller decides the scale.
 */
export function drawCard(ctx: CanvasRenderingContext2D, data: CardData): void {
  ctx.save();
  ctx.textBaseline = "alphabetic";
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";

  const top = data.topGame;
  const colour = cssRgb(data.colour);
  // Nearly black, leaning to the card's own hue.
  const ink = cssRgb([0.17, Math.min(0.035, data.colour[1]), data.colour[2]]);
  const right = top ? CARD_W - COVER_W - GUTTER : CARD_W - LEFT;
  const colW = right - LEFT;

  const font = (weight: number, size: number) => (ctx.font = `${weight} ${size}px ${FONT}`);
  const text = (s: string, x: number, y: number, align: CanvasTextAlign = "left") => {
    ctx.textAlign = align;
    ctx.fillText(s, x, y);
  };

  ctx.fillStyle = colour;
  ctx.fillRect(0, 0, CARD_W, CARD_H);

  // ---- the most-played game's cover, or its name on a dark strip
  if (top) {
    const x = CARD_W - COVER_W;
    ctx.save();
    ctx.beginPath();
    ctx.rect(x, 0, COVER_W, CARD_H);
    ctx.clip();
    if (top.cover) {
      fill(ctx, top.cover, x, 0, COVER_W, CARD_H);
    } else {
      ctx.fillStyle = ink;
      ctx.fillRect(x, 0, COVER_W, CARD_H);
      ctx.fillStyle = colour;
      font(900, 56);
      const lines = wrap(ctx, top.label, COVER_W - 80, 5);
      lines.forEach((l, i) => text(l, x + 40, CARD_H - 56 - (lines.length - 1 - i) * 60));
    }
    ctx.restore();
  }
  ctx.fillStyle = ink;

  // ---- who and when, and across from them whose card this is: the address
  // too, since the picture travels on its own
  font(900, 24);
  text("Hoard", right, 72, "right");
  font(600, 18);
  text("hoard.services", right, 97, "right");
  const brandW = ctx.measureText("hoard.services").width;
  if (data.avatar) drawAvatar(ctx, data.avatar, LEFT + 28, 74, 28);
  const nameX = data.avatar ? LEFT + 70 : LEFT;
  const nameW = right - brandW - 28 - nameX;
  font(900, 30);
  text(ellipsize(ctx, data.name, nameW), nameX, 72);
  font(600, 18);
  text(ellipsize(ctx, data.rangeLabel, nameW), nameX, 97);

  // ---- the hours. A phrase of two lines lifts everything above it.
  font(600, 22);
  const quote = data.quote ? wrap(ctx, data.quote, colW, 2) : [];
  const lift = quote.length > 1 ? 28 : 0;
  // By the ink and not by the letter boxes, which leave air around the digits:
  // the number starts and ends flush with the lines under it, and the tail of
  // a decimal comma ("3,4") stops short of them.
  let at = { left: 0, y: 0 };
  for (let big = 372; big > 80; big -= 4) {
    font(900, big);
    const m = ctx.measureText(data.hours);
    const y = Math.min(418, 438 - m.actualBoundingBoxDescent) - lift;
    at = { left: m.actualBoundingBoxLeft, y };
    const wide = m.actualBoundingBoxLeft + m.actualBoundingBoxRight;
    if (wide <= colW && y - m.actualBoundingBoxAscent >= 126) break;
  }
  text(data.hours, LEFT + at.left, at.y);
  font(900, 40);
  const unit = ellipsize(ctx, data.hoursUnit, colW);
  text(unit, LEFT, 474 - lift);
  if (top) {
    const x = LEFT + ctx.measureText(unit).width + 18;
    font(600, 20);
    text(ellipsize(ctx, top.label, right - x, top.line), x, 474 - lift);
  }
  font(600, 22);
  quote.forEach((l, i) => text(l, LEFT, 518 - lift + i * 28));

  // ---- the facts, ruled off from the rest. A value is never cut: the
  // columns take what they need, and the numbers shrink when that is not enough.
  ctx.fillRect(LEFT, 554, colW, 3);
  let size = 34;
  let widths: number[] = [];
  for (; size > 18; size -= 1) {
    widths = data.stats.map((s) => {
      font(600, 16);
      const label = ctx.measureText(s.label).width;
      font(900, size);
      return Math.max(label, ctx.measureText(s.value).width);
    });
    if (widths.reduce((a, w) => a + w, 0) + 16 * (widths.length - 1) <= colW) break;
  }
  factColumns(widths, colW).forEach((x, i) => {
    font(900, size);
    text(data.stats[i].value, LEFT + x, 601);
    font(600, 16);
    text(data.stats[i].label, LEFT + x, 625);
  });

  ctx.restore();
}

/** Pinta la tarjeta en un canvas ya dimensionado (CSS aparte). */
export function paint(canvas: HTMLCanvasElement, data: CardData, scale: number): void {
  canvas.width = Math.round(CARD_W * scale);
  canvas.height = Math.round(CARD_H * scale);
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  drawCard(ctx, data);
}

/**
 * Renders the card and returns the PNG in base64 (without the data URL's header,
 * which is what `wrapple_save_card` expects).
 *
 * When the canvas was tainted by a remote image with no CORS (the Cloud account's
 * avatar), `toDataURL` throws `SecurityError`; the drawing is then repeated without
 * the picture, which beats not being able to save anything.
 */
export function renderToPng(data: CardData, scale = 2): string {
  const canvas = document.createElement("canvas");
  paint(canvas, data, scale);
  try {
    return canvas.toDataURL("image/png").split(",")[1] ?? "";
  } catch {
    paint(canvas, { ...data, avatar: null }, scale);
    return canvas.toDataURL("image/png").split(",")[1] ?? "";
  }
}

/** Carga una imagen para el canvas. `null` si no se puede (y nunca lanza). */
export function loadImage(src: string, crossOrigin = false): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    if (crossOrigin) img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

/** Waits for our own fonts to be ready: drawing earlier drops the canvas back to
 *  the system font and the card comes out in a different typeface. */
export async function waitForFonts(): Promise<void> {
  if (!("fonts" in document)) return;
  try {
    await Promise.all([
      document.fonts.load(`900 40px "Geist Sans"`),
      document.fonts.load(`600 18px "Geist Sans"`),
    ]);
    await document.fonts.ready;
  } catch {
    /* da igual: se dibuja con lo que haya */
  }
}
