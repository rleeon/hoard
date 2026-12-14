/**
 * How a background sits in its box (`StagePicture.svelte`).
 *
 * Steam's wide art (its library hero, 3.1:1) is drawn to be cut: Steam itself
 * crops it to every window and asks studios to keep what matters in the
 * middle, so it fills the box as it always has. Anything else, a screenshot or
 * a picture of the user's own, is not: it fills the box too while that cuts
 * at most `MOST_CUT` off each side, and past that it is shown cut that much,
 * the rest of the box filled with the same picture blurred and darkened.
 * Chosen 14-12-2026 over cutting all of them (a 2.35:1 screenshot lost a
 * sixth of each side) and over showing all of them whole (a Steam hero left a
 * third of the window blurred).
 *
 * The blur is made here, once a picture, on a canvas `FILL_WIDTH` across, and
 * the box scales it up: a CSS filter over the whole window is painted on the
 * CPU on some WebKitGTK machines, in every frame of a fade.
 */

/** As wide as this for its height, or wider: shaped like Steam's wide art. */
export const HERO_SHAPED = 2.6;
/** The most a picture that is not Steam's wide art loses off each side. */
export const MOST_CUT = 0.12;

const FILL_WIDTH = 64;
/** The box blur's radius in px of the small copy, and how many times it is
 *  run: three box blurs are close to a gaussian one. */
const FILL_RADIUS = 3;
const FILL_PASSES = 3;
/** How bright the fill is next to the picture. */
const FILL_DIM = 0.55;

/** `ar` is the picture's width over its height, 0 when it could not be read;
 *  `fill` is set when the picture is not Steam's wide art. */
export type StageShape = { ar: number; fill: string | null };

/** The last few, newest last. A fill goes with its entry. */
const KEPT = 24;
const shapes = new Map<string, StageShape>();
const pending = new Map<string, Promise<StageShape>>();

/** The shape of `url` if it is known already, for drawing it right the first
 *  time without waiting. */
export function shapeNow(url: string | null | undefined): StageShape | null {
  return url ? (shapes.get(url) ?? null) : null;
}

/** The shape of `url`, read once. `img` is the same picture decoded already,
 *  when the caller has it. */
export function stageShape(url: string, img?: HTMLImageElement): Promise<StageShape> {
  const known = shapes.get(url);
  if (known) return Promise.resolve(known);
  const going = pending.get(url);
  if (going) return going;
  const p = measure(url, img).then((shape) => {
    pending.delete(url);
    // One that could not be read is asked again next time.
    if (shape.ar > 0) {
      shapes.set(url, shape);
      while (shapes.size > KEPT) {
        const [old, gone] = shapes.entries().next().value!;
        shapes.delete(old);
        if (gone.fill) URL.revokeObjectURL(gone.fill);
      }
    }
    return shape;
  });
  pending.set(url, p);
  return p;
}

async function measure(url: string, given?: HTMLImageElement): Promise<StageShape> {
  const img = given ?? new Image();
  if (!given) img.src = url;
  try {
    await img.decode();
  } catch {
    return { ar: 0, fill: null };
  }
  const ar = img.naturalWidth / Math.max(1, img.naturalHeight);
  if (!(ar > 0) || ar >= HERO_SHAPED) return { ar: ar > 0 ? ar : 0, fill: null };
  return { ar, fill: await blurredFill(img, ar) };
}

/** `img` small, blurred and darkened, as a picture of its own. `null` when
 *  it cannot be read back: one straight from another site (a Steam thumbnail
 *  in the shop before its copy is made) is then left to fill the box. */
async function blurredFill(img: HTMLImageElement, ar: number): Promise<string | null> {
  const w = FILL_WIDTH;
  const h = Math.max(1, Math.min(4 * FILL_WIDTH, Math.round(w / ar)));
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(img, 0, 0, w, h);
  let px: ImageData;
  try {
    px = ctx.getImageData(0, 0, w, h);
  } catch {
    return null;
  }
  for (let i = 0; i < FILL_PASSES; i++) {
    boxBlur(px.data, w, h, FILL_RADIUS, 4, w * 4);
    boxBlur(px.data, h, w, FILL_RADIUS, w * 4, 4);
  }
  for (let i = 0; i < px.data.length; i += 4) {
    px.data[i] *= FILL_DIM;
    px.data[i + 1] *= FILL_DIM;
    px.data[i + 2] *= FILL_DIM;
  }
  ctx.putImageData(px, 0, 0);
  const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
  return blob ? URL.createObjectURL(blob) : null;
}

/** One box blur of `data` along lines `len` long, `lines` of them: `step` is
 *  the distance between two pixels of a line, `next` between two lines. The
 *  edge pixel stands in for what is past the edge. */
function boxBlur(
  data: Uint8ClampedArray,
  len: number,
  lines: number,
  r: number,
  step: number,
  next: number,
): void {
  const line = new Float32Array(len * 3);
  const span = 2 * r + 1;
  for (let l = 0; l < lines; l++) {
    const base = l * next;
    for (let i = 0; i < len; i++) {
      const at = base + i * step;
      line[i * 3] = data[at];
      line[i * 3 + 1] = data[at + 1];
      line[i * 3 + 2] = data[at + 2];
    }
    for (let c = 0; c < 3; c++) {
      let sum = 0;
      for (let k = -r; k <= r; k++) sum += line[Math.min(len - 1, Math.max(0, k)) * 3 + c];
      for (let i = 0; i < len; i++) {
        data[base + i * step + c] = sum / span;
        sum +=
          line[Math.min(len - 1, i + r + 1) * 3 + c] - line[Math.max(0, i - r) * 3 + c];
      }
    }
  }
}
