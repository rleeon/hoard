/**
 * The colour of a game's art, for the page behind its details: a gradient of
 * it instead of the cover blurred (he did not want the blur), and instead of
 * nothing for the games with no wide art.
 *
 * Read once per game off the smallest cover step, scaled down to 12x18 on a
 * canvas: 216 pixels, a fraction of a millisecond, and the answer is kept for
 * the session. Vivid pixels count more than grey ones, so a dark poster with a
 * red logo comes out red and not mud brown.
 */
import { coverKey, coverSize, coverUrl } from "../../lib/stores/covers";

const known = new Map<string, Promise<string | null>>();

export function tintOf(appId: number | null, slug: string): Promise<string | null> {
  const key = coverKey(appId, slug);
  if (!key) return Promise.resolve(null);
  let hit = known.get(key);
  if (!hit) {
    hit = coverUrl(key, coverSize(96)).then((url) => (url ? measure(url) : null)).catch(() => null);
    known.set(key, hit);
  }
  return hit;
}

async function measure(url: string): Promise<string | null> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const w = 12;
  const h = 18;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.drawImage(img, 0, 0, w, h);
  const px = ctx.getImageData(0, 0, w, h).data;
  let r = 0;
  let g = 0;
  let b = 0;
  let total = 0;
  for (let i = 0; i < px.length; i += 4) {
    const hi = Math.max(px[i], px[i + 1], px[i + 2]);
    const lo = Math.min(px[i], px[i + 1], px[i + 2]);
    if (hi < 40) continue;
    const weight = ((hi - lo) / hi) ** 2 * (hi / 255) + 0.02;
    r += px[i] * weight;
    g += px[i + 1] * weight;
    b += px[i + 2] * weight;
    total += weight;
  }
  if (total === 0) return null;
  // Same hue at a fixed brightness: the gradient's alphas decide how loud it
  // is, not how bright the poster happened to be.
  const peak = Math.max(r, g, b) / total || 1;
  const k = 210 / peak;
  const c = (v: number) => Math.round(Math.min(255, (v / total) * k));
  return `${c(r)} ${c(g)} ${c(b)}`;
}
