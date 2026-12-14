/**
 * `make_stage` and `make_cover_stage` (`covers.rs`) for the mock: the browser
 * has no Rust to ask, and without these the mock showed the wide art as it
 * comes, sharper and brighter than the app ever does. Close enough to judge
 * a setting by, not byte for byte: the blur is the canvas's, with the edges
 * stretched out under it the way the Rust one clamps them.
 *
 * Only `mock.ts` imports this, and only in development.
 */
import type { StagePicture } from "../../lib/stores/debug";

const STAGE_MAX_WIDTH = 1920;
const COVER_STAGE_WIDTH = 480;

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toSrgb = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
const LINEAR = Array.from({ length: 256 }, (_, i) => toLinear(i / 255));
const byte = (c: number) => Math.max(0, Math.min(255, Math.round(c)));

function canvas(w: number, h: number): CanvasRenderingContext2D {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return c.getContext("2d", { willReadFrequently: true })!;
}

/** `src` drawn `w` x `h`, blurred by `sigma` px. */
function blurred(src: CanvasImageSource, w: number, h: number, sigma: number): ImageData {
  const ctx = canvas(w, h);
  if (sigma < 0.05) {
    ctx.drawImage(src, 0, 0, w, h);
  } else {
    const m = Math.ceil(sigma * 3);
    ctx.filter = `blur(${sigma}px)`;
    ctx.drawImage(src, -m, -m, w + 2 * m, h + 2 * m);
  }
  return ctx.getImageData(0, 0, w, h);
}

function tone(img: ImageData, t: StagePicture, saturation: number): void {
  const d = img.data;
  const roll = t.knee < 1 && t.ceiling > t.knee;
  let sum = 0;
  for (let i = 0; i < d.length; i += 4) {
    let r = d[i];
    let g = d[i + 1];
    let b = d[i + 2];
    if (Math.abs(saturation - 1) > 0.001) {
      const l = 0.213 * r + 0.715 * g + 0.072 * b;
      r = byte(l + (r - l) * saturation);
      g = byte(l + (g - l) * saturation);
      b = byte(l + (b - l) * saturation);
    }
    let lr = LINEAR[r] * t.exposure;
    let lg = LINEAR[g] * t.exposure;
    let lb = LINEAR[b] * t.exposure;
    const luma = 0.2126 * lr + 0.7152 * lg + 0.0722 * lb;
    if (roll && luma > t.knee) {
      const room = t.ceiling - t.knee;
      const k = (t.knee + room * (1 - Math.exp(-(luma - t.knee) / room))) / luma;
      lr *= k;
      lg *= k;
      lb *= k;
    }
    d[i] = byte(toSrgb(Math.min(1, lr)) * 255);
    d[i + 1] = byte(toSrgb(Math.min(1, lg)) * 255);
    d[i + 2] = byte(toSrgb(Math.min(1, lb)) * 255);
    sum += 0.2126 * LINEAR[d[i]] + 0.7152 * LINEAR[d[i + 1]] + 0.0722 * LINEAR[d[i + 2]];
  }
  const mean = sum / (d.length / 4);
  if (t.meanMax < 1 && mean > t.meanMax) {
    const k = t.meanMax / mean;
    const dim = LINEAR.map((l) => byte(toSrgb(l * k) * 255));
    for (let i = 0; i < d.length; i += 4) {
      d[i] = dim[d[i]];
      d[i + 1] = dim[d[i + 1]];
      d[i + 2] = dim[d[i + 2]];
    }
  }
}

async function encode(img: ImageData): Promise<ArrayBuffer> {
  const ctx = canvas(img.width, img.height);
  ctx.putImageData(img, 0, 0);
  const blob = await new Promise<Blob>((ok) => ctx.canvas.toBlob((b) => ok(b!), "image/jpeg", 0.9));
  return blob.arrayBuffer();
}

export async function makeStage(buf: ArrayBuffer, t: StagePicture): Promise<ArrayBuffer> {
  const art = await createImageBitmap(new Blob([buf]));
  const w = Math.min(art.width, STAGE_MAX_WIDTH);
  const h = Math.max(1, Math.round((art.height * w) / art.width));
  const perPx = h / 1000;
  const sharp = blurred(art, w, h, t.blurRight * perPx);
  if (t.blurLeft !== t.blurRight) {
    const soft = blurred(art, w, h, t.blurLeft * perPx);
    const from = t.splitFrom * w;
    const to = Math.max(t.splitTo, t.splitFrom + 0.001) * w;
    for (let x = 0; x < w; x++) {
      const k = Math.max(0, Math.min(1, (x - from) / (to - from)));
      if (k >= 1) continue;
      for (let y = 0; y < h; y++) {
        const i = (y * w + x) * 4;
        for (let c = 0; c < 3; c++) {
          sharp.data[i + c] = Math.round(soft.data[i + c] + (sharp.data[i + c] - soft.data[i + c]) * k);
        }
      }
    }
  }
  tone(sharp, t, t.saturation);
  return encode(sharp);
}

export async function makeCoverStage(buf: ArrayBuffer, t: StagePicture): Promise<ArrayBuffer> {
  const art = await createImageBitmap(new Blob([buf]));
  const band = Math.min(Math.floor((art.width * 9) / 16), art.height);
  const crop = canvas(art.width, band);
  crop.drawImage(art, 0, (art.height - band) / 2, art.width, band, 0, 0, art.width, band);
  const h = Math.max(1, Math.round((band * COVER_STAGE_WIDTH) / art.width));
  const img = blurred(crop.canvas, COVER_STAGE_WIDTH, h, (t.coverBlur * h) / 1000);
  tone(img, t, t.coverSaturation);
  return encode(img);
}
