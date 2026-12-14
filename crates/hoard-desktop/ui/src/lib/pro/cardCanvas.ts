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
 * (1x) and the PNG that gets saved (2x).
 *
 * The look is the poster, his pick of three (14-12-2026): the hours as large as
 * the left half allows, and the most-played game's cover standing on the right
 * over a blur of itself.
 *
 * Mind the images: the export's `toDataURL` fails when the canvas is tainted, and
 * that happens the moment you draw a remote image without CORS. That is why the
 * local picture (bytes Rust gives us, our own blob) and the covers (likewise) are
 * safe, while the Cloud account's avatar is a Google URL that may or may not answer
 * with CORS. `renderToPng` accounts for it: if the export blows up, it draws again
 * without the remote avatar.
 */

export type CardStat = { label: string; value: string };

export type CardData = {
  name: string;
  /** The local picture, or the account's. `null` draws no picture at all: a
   *  letter standing in for a face was asked to go (13-12-2026). */
  avatar: HTMLImageElement | null;
  /** `null` when the user took the phrase off the card. */
  quote: string | null;
  /** "Last 7 days", "Last month" and so on, already translated. */
  rangeLabel: string;
  /** Beside the brand: the year the card is made in. */
  year: number;
  /** The range's hours, the card's big number, and its unit ("hours"). */
  hours: string;
  hoursUnit: string;
  /** The small facts along the bottom. */
  stats: CardStat[];
  topGame: { label: string; hours: string; cover: HTMLImageElement | null } | null;
  /** The label above the most-played game. */
  topGameLabel: string;
  palette: CardPalette;
};

export const CARD_W = 1200;
export const CARD_H = 675;

const FONT = '"Geist Sans", ui-sans-serif, system-ui, sans-serif';

// ---- colour
// The card follows an accent like the rest of the app. The canvas gets plain
// sRGB rather than `oklch()` strings: older WebKitGTK builds ignore a
// fillStyle they cannot parse and silently keep the previous colour.

export type CardPalette = {
  bg: string;
  /** The background at 55 % and 15 %, for the fade over the art. */
  bgSoft: string;
  bgFaint: string;
  /** Boxes on the card: a step above the background, same hue. */
  surface: string;
  /** Empty activity tile. */
  empty: string;
  a300: string;
  a400: string;
  /** Translucent accent for the cover placeholder. */
  tint: string;
};

type Oklch = [number, number, number];

function toLinear(c: number): number {
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function fromLinear(c: number): number {
  const v = c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
  return Math.min(1, Math.max(0, v));
}

function hexToOklch(hex: string): Oklch {
  const n = parseInt(hex.slice(1), 16);
  const r = toLinear(((n >> 16) & 255) / 255);
  const g = toLinear(((n >> 8) & 255) / 255);
  const b = toLinear((n & 255) / 255);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [L, Math.hypot(A, B), ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360];
}

function oklchToRgb([L, C, H]: Oklch): [number, number, number] {
  const h = (H * Math.PI) / 180;
  const A = C * Math.cos(h);
  const B = C * Math.sin(h);
  const l = (L + 0.3963377774 * A + 0.2158037573 * B) ** 3;
  const m = (L - 0.1055613458 * A - 0.0638541728 * B) ** 3;
  const s = (L - 0.0894841775 * A - 1.291485548 * B) ** 3;
  return [
    fromLinear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    fromLinear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    fromLinear(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ].map((v) => Math.round(v * 255)) as [number, number, number];
}

const rgb = ([r, g, b]: [number, number, number], a = 1) =>
  a === 1 ? `rgb(${r},${g},${b})` : `rgba(${r},${g},${b},${a})`;

// The stock look: Tailwind's emerald, the ramp the app shows while Settings is
// on its first gem. The neutrals are the card's own near-blacks.
const STOCK = {
  bg: "#050807",
  surface: "#0f1211",
  empty: "#1b2320",
  a300: "#6ee7b7",
  a400: "#34d399",
  a500: "#10b981",
  a700: "#047857",
  a900: "#064e3b",
};

function hexRgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/**
 * The colours for a hue, with the same lightness and chroma per step the app
 * repaints its emerald ramp with (`ACCENT_STOPS`). `null` is the stock emerald.
 */
export function cardPalette(
  hue: number | null,
  stops: [string, number, number][],
): CardPalette {
  let c: Record<keyof typeof STOCK, [number, number, number]>;
  if (hue == null) {
    c = Object.fromEntries(
      Object.entries(STOCK).map(([k, v]) => [k, hexRgb(v)]),
    ) as typeof c;
  } else {
    const stop = (name: string): Oklch => {
      const [, l, ch] = stops.find(([k]) => k === `--color-emerald-${name}`)!;
      return [l, ch, hue];
    };
    // The neutrals keep their lightness and chroma and only lean to the hue,
    // the way the app's greys follow `--tint-hue`.
    const lean = (hex: string): [number, number, number] => {
      const [l, ch] = hexToOklch(hex);
      return oklchToRgb([l, ch, hue]);
    };
    c = {
      bg: lean(STOCK.bg),
      surface: lean(STOCK.surface),
      empty: lean(STOCK.empty),
      a300: oklchToRgb(stop("300")),
      a400: oklchToRgb(stop("400")),
      a500: oklchToRgb(stop("500")),
      a700: oklchToRgb(stop("700")),
      a900: oklchToRgb(stop("900")),
    };
  }
  return {
    bg: rgb(c.bg),
    bgSoft: rgb(c.bg, 0.55),
    bgFaint: rgb(c.bg, 0.15),
    surface: rgb(c.surface),
    empty: rgb(c.empty),
    a300: rgb(c.a300),
    a400: rgb(c.a400),
    tint: rgb(c.a500, 0.16),
  };
}

/** A rounded rectangle by hand: `ctx.roundRect` is not in every WebKit we have to
 *  support (SteamOS lags behind). */
function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  const rad = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

/** Splits a text into at most `maxLines` lines that fit `maxWidth`. The last one is
 *  trimmed with an ellipsis when it still overflows. */
function wrap(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
  maxLines: number,
): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const lines: string[] = [];
  let line = words[0];
  for (let i = 1; i < words.length; i++) {
    const candidate = `${line} ${words[i]}`;
    if (ctx.measureText(candidate).width <= maxWidth) {
      line = candidate;
    } else {
      lines.push(line);
      line = words[i];
      if (lines.length === maxLines) break;
    }
  }
  if (lines.length < maxLines) lines.push(line);
  // Japanese and Chinese do not separate on spaces: when a single "word" does not
  // fit, it has to be cut by characters.
  const out: string[] = [];
  for (const l of lines.slice(0, maxLines)) {
    if (ctx.measureText(l).width <= maxWidth) {
      out.push(l);
      continue;
    }
    let cur = "";
    for (const ch of l) {
      if (ctx.measureText(cur + ch).width > maxWidth) {
        if (out.length + 1 >= maxLines) break;
        out.push(cur);
        cur = ch;
      } else {
        cur += ch;
      }
    }
    out.push(cur);
  }
  const clipped = out.slice(0, maxLines);
  const last = clipped.length - 1;
  if (last >= 0 && ctx.measureText(clipped[last]).width > maxWidth) {
    let s = clipped[last];
    while (s.length > 1 && ctx.measureText(`${s}…`).width > maxWidth) {
      s = s.slice(0, -1);
    }
    clipped[last] = `${s}…`;
  }
  return clipped;
}

/** Trims a single-line text to the available width. */
function ellipsize(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string {
  if (ctx.measureText(text).width <= maxWidth) return text;
  let s = text;
  while (s.length > 1 && ctx.measureText(`${s}…`).width > maxWidth) s = s.slice(0, -1);
  return `${s}…`;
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
  // `cover`: fill the circle, cropping the excess off the long side.
  const scale = Math.max((r * 2) / img.width, (r * 2) / img.height);
  const w = img.width * scale;
  const h = img.height * scale;
  ctx.drawImage(img, cx - w / 2, cy - h / 2, w, h);
  ctx.restore();
}

/** Draws `img` over the box, filling it and cropping the long side. */
function drawCover(
  ctx: CanvasRenderingContext2D,
  img: HTMLImageElement | HTMLCanvasElement,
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

/** A soft blur of the image without `ctx.filter`, which the WebKit builds we
 *  ship on do not all have: shrunk to a few pixels in two steps, then drawn
 *  large with smoothing, which spreads them into a wash of its colours. */
function blurred(img: HTMLImageElement): HTMLCanvasElement {
  const step = (src: HTMLImageElement | HTMLCanvasElement, w: number, h: number) => {
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    const cx = c.getContext("2d");
    if (cx) {
      cx.imageSmoothingEnabled = true;
      cx.imageSmoothingQuality = "high";
      cx.drawImage(src, 0, 0, w, h);
    }
    return c;
  };
  return step(step(img, 48, 72), 10, 15);
}

const POSTER = { x: 814, y: 70, w: 300, h: 450 };

/**
 * Paints the whole card into the given context, in logical 1200×675 coordinates.
 * The caller decides the scale.
 */
export function drawCard(ctx: CanvasRenderingContext2D, data: CardData): void {
  ctx.save();
  ctx.textBaseline = "alphabetic";
  ctx.textAlign = "left";

  const pal = data.palette;
  const top = data.topGame;
  // The left column, cut short when the poster takes the right.
  const colW = top ? 600 : CARD_W - 112;

  ctx.fillStyle = pal.bg;
  ctx.fillRect(0, 0, CARD_W, CARD_H);

  // ---- the art behind the poster: the cover itself, blurred and dimmed,
  // fading into the background towards the words.
  if (top?.cover) {
    ctx.save();
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    drawCover(ctx, blurred(top.cover), 540, -40, CARD_W - 500, CARD_H + 80);
    ctx.restore();
    ctx.fillStyle = "rgba(0,0,0,0.38)";
    ctx.fillRect(540, 0, CARD_W - 540, CARD_H);
  }
  const fade = ctx.createLinearGradient(0, 0, CARD_W, 0);
  fade.addColorStop(0.42, pal.bg);
  fade.addColorStop(0.62, pal.bgSoft);
  fade.addColorStop(1, pal.bgFaint);
  ctx.fillStyle = fade;
  ctx.fillRect(0, 0, CARD_W, CARD_H);

  // ---- brand: Hoard and the year
  ctx.font = `900 24px ${FONT}`;
  ctx.fillStyle = "#fafafa";
  ctx.fillText("Hoard", 56, 72);
  ctx.fillStyle = pal.a400;
  ctx.fillText(String(data.year), 56 + ctx.measureText("Hoard").width + 9, 72);

  // ---- identity: without a picture the name takes its place
  if (data.avatar) drawAvatar(ctx, data.avatar, 90, 146, 34);
  const nameX = data.avatar ? 140 : 56;
  const nameW = 56 + colW - nameX;
  ctx.fillStyle = "#fafafa";
  ctx.font = `900 40px ${FONT}`;
  ctx.fillText(ellipsize(ctx, data.name, nameW), nameX, 146);
  ctx.fillStyle = "#a1a1aa";
  ctx.font = `600 18px ${FONT}`;
  ctx.fillText(ellipsize(ctx, data.rangeLabel, nameW), nameX + 1, 178);

  // ---- the hours, as large as the column allows
  const hoursY = data.quote == null ? 410 : 398;
  let big = 168;
  let unit = 52;
  for (;;) {
    ctx.font = `900 ${big}px ${FONT}`;
    const nw = ctx.measureText(data.hours).width;
    ctx.font = `900 ${unit}px ${FONT}`;
    const uw = ctx.measureText(data.hoursUnit).width;
    if (nw + 12 + uw <= colW || big <= 80) break;
    big -= 8;
    unit = Math.round(big * 0.31);
  }
  ctx.font = `900 ${big}px ${FONT}`;
  ctx.fillStyle = "#f4f4f5";
  ctx.fillText(data.hours, 52, hoursY);
  const afterNum = 52 + ctx.measureText(data.hours).width + 12;
  ctx.font = `900 ${unit}px ${FONT}`;
  ctx.fillStyle = "#a1a1aa";
  ctx.fillText(ellipsize(ctx, data.hoursUnit, 56 + colW - afterNum), afterNum, hoursY);

  // ---- phrase
  if (data.quote != null) {
    ctx.fillStyle = "#e4e4e7";
    ctx.font = `italic 700 23px ${FONT}`;
    wrap(ctx, data.quote, colW, 2).forEach((l, i) => ctx.fillText(l, 56, 452 + i * 30));
  }

  // ---- the facts along the bottom, each as wide as its longer line
  const cols = data.stats.map((s) => {
    ctx.font = `900 32px ${FONT}`;
    const vw = ctx.measureText(s.value).width;
    ctx.font = `700 15px ${FONT}`;
    return Math.max(vw, ctx.measureText(s.label).width);
  });
  const used = cols.reduce((a, w) => a + w, 0);
  const gap = cols.length > 1 ? Math.max(14, Math.min(30, (colW - used) / (cols.length - 1))) : 0;
  let fx = 56;
  data.stats.forEach((s, i) => {
    const w = Math.min(cols[i], 56 + colW - fx);
    if (w <= 0) return;
    ctx.fillStyle = "#fafafa";
    ctx.font = `900 32px ${FONT}`;
    ctx.fillText(ellipsize(ctx, s.value, w), fx, 582);
    ctx.fillStyle = "#a1a1aa";
    ctx.font = `700 15px ${FONT}`;
    ctx.fillText(ellipsize(ctx, s.label, w), fx, 604);
    fx += w + gap;
  });

  // ---- the poster: the most-played game's cover, with its name under it
  if (top) {
    const { x, y, w, h } = POSTER;
    ctx.save();
    ctx.shadowColor = "rgba(0,0,0,0.6)";
    ctx.shadowBlur = 60;
    ctx.shadowOffsetY = 24;
    roundRect(ctx, x, y, w, h, 22);
    ctx.fillStyle = pal.surface;
    ctx.fill();
    ctx.restore();
    ctx.save();
    roundRect(ctx, x, y, w, h, 22);
    ctx.clip();
    if (top.cover) {
      drawCover(ctx, top.cover, x, y, w, h);
    } else {
      // No cover: the game's name written on the poster, never a lone letter.
      ctx.fillStyle = pal.tint;
      ctx.fillRect(x, y, w, h);
      ctx.fillStyle = pal.a300;
      ctx.font = `900 34px ${FONT}`;
      ctx.textAlign = "center";
      const lines = wrap(ctx, top.label, w - 48, 4);
      const y0 = y + h / 2 - ((lines.length - 1) * 40) / 2 + 12;
      lines.forEach((l, i) => ctx.fillText(l, x + w / 2, y0 + i * 40));
    }
    ctx.restore();

    ctx.textAlign = "center";
    ctx.fillStyle = pal.a400;
    ctx.font = `900 14px ${FONT}`;
    ctx.fillText(ellipsize(ctx, data.topGameLabel.toUpperCase(), w + 40), x + w / 2, 552);
    ctx.fillStyle = "#fafafa";
    ctx.font = `900 24px ${FONT}`;
    ctx.fillText(ellipsize(ctx, `${top.label} · ${top.hours}`, w + 40), x + w / 2, 584);
    ctx.textAlign = "left";
  }

  // ---- footer: the address, since the picture travels on its own
  ctx.textAlign = "right";
  ctx.fillStyle = pal.a400;
  ctx.font = `700 18px ${FONT}`;
  ctx.fillText("hoard.services", CARD_W - 56, CARD_H - 38);
  ctx.textAlign = "left";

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
      document.fonts.load(`italic 700 23px "Geist Sans"`),
      document.fonts.load(`600 18px "Geist Sans"`),
    ]);
    await document.fonts.ready;
  } catch {
    /* da igual: se dibuja con lo que haya */
  }
}
