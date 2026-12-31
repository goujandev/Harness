import lady from '../art/maria.dots?url';
import owl from '../art/owl.dots?url';
import type { Artwork } from './types';

type Picture = Exclude<Artwork, 'none'>;
const sources = { owl, maria: lady };
const cache = new Map<string, Promise<Uint8Array>>();
function load(key: Picture) {
  if (!cache.has(key)) cache.set(key, fetch(sources[key]).then(async r => {
    if (!r.ok) throw new Error('Artwork unavailable');
    return new Uint8Array(await r.arrayBuffer());
  }));
  return cache.get(key)!;
}

// Keep the screen aligned with *physical* display pixels. Resampling a
// pre-dithered portrait in CSS creates large interference bands at 125/150%.
const bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const clamp = (n: number) => Math.min(1, Math.max(0, n));

// Keep the spacing of the reference's existing dots. Re-applying an ordered
// screen here would erase the softer halftones along the eyes and feathers.
let ink: { hex: string; source: HTMLCanvasElement } | undefined;
function owlInk(data: Uint8Array, w: number, h: number, hex: string) {
  if (ink?.hex === hex) return ink.source;
  const tint = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const peak = Math.max(...tint);
  const rgb = tint.map(c => Math.max(0, c - .15 * (peak - c)));
  const lut = new Uint32Array(256);
  for (let v = 1; v < 256; v++) {
    const white = (v >> 6) * .31;
    const [r, g, b] = rgb.map(x => Math.round((1 - white) * x + white * 208));
    lut[v] = (Math.round((v & 63) * 255 / 63) << 24) | (b << 16) | (g << 8) | r;
  }
  const source = document.createElement('canvas');
  source.width = w; source.height = h;
  const ctx = source.getContext('2d')!, img = ctx.createImageData(w, h);
  const dst = new Uint32Array(img.data.buffer);
  for (let k = 0; k < dst.length; k++) dst[k] = lut[data[k + 4]];
  ctx.putImageData(img, 0, 0);
  ink = { hex, source };
  return source;
}

function brush(hex: string, pitch: number) {
  const rgb = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
  const table = new Uint32Array(4096 * pitch * pitch);
  for (let v = 1; v < 256; v++) {
    const light = (v >> 6) * .267;
    const density = (v & 63) / 63;
    const [r, g, b] = rgb.map(x => Math.round((1 - light) * x + light * 235));
    for (let i = 0; i < 16; ++i) {
      const threshold = (bayer[i] + .5) / 16;
      const strength = clamp((density * 1.38 - threshold) * 7 + .5);
      if (!strength) continue;
      const radius = pitch * (.25 + .27 * density);
      for (let y = 0; y < pitch; y++) for (let x = 0; x < pitch; x++) {
        const dist = Math.hypot(x + .5 - pitch / 2, y + .5 - pitch / 2);
        // Keep the 2px cells legible at 100% display scaling.
        const coverage = pitch === 2 ? (x === 0 && y === 0 ? 1 : x + y === 1 ? .09 + density * .82 : density ** 2 * .64)
          : pitch === 1 ? 1 : clamp(radius + .5 - dist);
        const alpha = Math.round(255 * coverage * strength);
        table[(16 * v + i) * pitch * pitch + y * pitch + x] = (alpha << 24) | (b << 16) | (g << 8) | r;
      }
    }
  }
  return table;
}

/** Blend neighbouring tones before applying the ordered screen once. */
function resample(data: Uint8Array, w: number, x: number, y: number) {
  const l = Math.floor(x), t = Math.floor(y);
  const a = x - l, b = y - t, base = 4 + t * w + l;
  const tl = data[base], tr = data[base + 1], bl = data[base + w], br = data[base + w + 1];
  const d = ((1 - a) * (tl & 63) + a * (tr & 63)) * (1 - b) + ((1 - a) * (bl & 63) + a * (br & 63)) * b;
  const hi = data[base + (a > .5 ? 1 : 0) + (b > .5 ? w : 0)] & 192;
  return Math.round(d) | hi;
}

export async function render(canvas: HTMLCanvasElement, key: Picture, hex: string, thumbnail: boolean, faded: boolean, cancelled: () => boolean) {
  const data = await load(key);
  if (cancelled()) return;
  const w = data[0] + data[1] * 256, h = data[2] + data[3] * 256;
  const dpr = devicePixelRatio || 1;
  const width = Math.round(canvas.clientWidth * dpr), height = Math.round(canvas.clientHeight * dpr);
  if (!width || !height) return;
  const pitch = thumbnail ? 1 : Math.max(2, Math.min(5, Math.round(Math.max(1.7 * dpr, width / 595))));
  const maria = key === 'maria';
  const scale = maria
    ? (thumbnail ? 2 * width / w : faded ? Math.min(width * 1.3 / w, height * 1.64 / h) : Math.min(width / w, height / h))
    : Math.max(width / w, height / h);
  const left = maria && thumbnail ? width / 2 - scale * w * .62
    : maria && faded ? width - scale * w * .83 : (width - scale * w) / 2;
  const top = maria ? 0 : Math.min(0, height - scale * h) * .08;
  const surface = canvas.getContext('2d')!;
  canvas.width = width;
  canvas.height = height;
  if (key === 'owl') {
    surface.imageSmoothingQuality = 'high';
    surface.drawImage(owlInk(data, w, h, hex), Math.round(left), Math.round(top), Math.round(scale*w), Math.round(scale*h));
    canvas.dataset.painted = key;
    return;
  }
  const image = surface.createImageData(width, height);
  const target = new Uint32Array(image.data.buffer);
  const palette = brush(hex, pitch);
  for (let y = 0; y + pitch <= height; y += pitch) {
    const sy = (y + pitch / 2 - top) / scale;
    if (sy < 0 || sy >= h) continue;
    for (let x = 0; x + pitch <= width; x += pitch) {
      const sx = (x + pitch / 2 - left) / scale;
      if (sx < 0 || sx >= w) continue;
      const value = resample(data, w, Math.min(w - 1.001, sx), Math.min(h - 1.001, sy));
      if (!(value & 63)) continue;
      const at = ((value << 4) + (y / pitch % 4) * 4 + x / pitch % 4) * pitch * pitch;
      let p = y * width + x;
      for (let j = 0, k = at; j < pitch; j++, p += width) {
        for (let dx = 0; dx < pitch; dx++) target[p + dx] = palette[k++];
      }
    }
  }
  surface.putImageData(image, 0, 0);
  canvas.dataset.painted = key;
}
