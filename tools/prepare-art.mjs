// Compile the supplied references to two small, colour-independent grids of dot
// intensities. No photograph, screenshot, UI chrome or runtime image editor ships.
import { readFileSync, writeFileSync } from 'node:fs';
import { PNG } from 'pngjs';

const read = file => PNG.sync.read(readFileSync(new URL('../design-references/' + file + '.png', import.meta.url)));
const clamp = x => Math.min(1, Math.max(0, x));
function grid(name, width, height, pitch, sample) {
  const w = Math.ceil(width / pitch), h = Math.ceil(height / pitch);
  const bytes = Buffer.alloc(4 + w * h);
  bytes.writeUInt16LE(w, 0);
  bytes.writeUInt16LE(h, 2);
  for (let j = 0; j < h; ++j) for (let i = 0; i < w; ++i) {
    const [density, white] = sample((i + .5) * pitch | 0, (j + .5) * pitch | 0);
    bytes[4 + j * w + i] = Math.round(clamp(density) * 63) | (Math.round(clamp(white) * 3) << 6);
  }
  writeFileSync(new URL('../ui/art/' + name + '.dots', import.meta.url), bytes);
  console.log(name, w, '×', h, 'cells');
}

// A short binomial kernel keeps the old screen pattern from interfering
// with the new dot matrix at fractional Windows display scales.
const weight = [1, 4, 6, 4, 1];
function sample(img, x, y) {
  let r = 0, g = 0, b = 0, a = 0, peak = 0;
  x = Math.max(2, Math.min(img.width - 3, x));
  y = Math.max(2, Math.min(img.height - 3, y));
  for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) {
    const idx = 4 * (x + i + img.width * (y + j));
    const k = weight[j + 2] * weight[i + 2] / 256;
    r += k * img.data[idx]; g += k * img.data[idx + 1]; b += k * img.data[idx + 2]; a += k * img.data[idx + 3];
    peak = Math.max(peak, img.data[idx + 1]);
  }
  return [r, g, b, a, peak];
}

const screenshot = read('owl-reference'), fill = read('owl-fill');
function owl(x, y) {
  // The original already has a five-pixel halftone. Keep its exact screen
  // and recover only ink coverage and silver highlights from the tinted glass.
  const i = (screenshot.width * y + x) * 4;
  const r = screenshot.data[i], g = screenshot.data[i+1];
  const t = clamp((y - 560) / 240);
  const matte = (39 + 14 * clamp((x - 560) / 1290)) * (1 - t) + 24 * t;
  if (g < matte + 10 || (g < 68 && g - r < 11)) return [0, 0];
  const ink = clamp((g - matte) / (204 - matte));
  const silver = clamp(1 - (g - r - 2) / Math.max(22, 118 * ink));
  return [ink, silver];
}

grid('owl', 1476, 1124, 1, (sx, sy) => {
  const x = sx + 536, y = sy + 94;
  // Resolve the small missing strip across the face from nearby rows. The
  // reference contains a heading here, never sample any part of the letters.
  if (x > 1076 && x < 1473 && y >= 521 && y <= 552) {
    const k = (y - 521) / 31;
    const top = owl(x, y - 35), bot = owl(x, y + 35);
    return top.map((t, i) => t * (1 - k) + bot[i] * k);
  }
  if (x > 1932 && y > 1165) return owl(x, 1165 - (y - 1165));
  if ((x >= 799 && x <= 1750 && y >= 1018) || (x >= 797 && x < 989 && y >= 972)) {
    // Continue adjacent halftone cells across the edges of the original UI,
    // then blend to the recovered shoulder and hair underneath the composer.
    const [r, g, , a] = sample(fill, Math.round(sx / 1476 * fill.width), Math.round(sy / 1124 * fill.height));
    const right = x > 1480, strip = x < 989;
    const depth = y - (strip ? 972 : 1018);
    const side = 1750 - x;
    const weight = clamp(Math.min((depth - 19) / 75, (side - 16) / 80));
    const nearby = side < depth && right ? owl(x + 10 * Math.ceil((side + 4) / 5), y)
      : owl(x - (strip && x >= 855 ? 5 : 0), y - 25 * Math.ceil((depth + 4) / 25));
    const dx = (sx + 2.5) % 5 - 2.5, dy = (sy + 2.5) % 5 - 2.5;
    const dot = clamp(1.95 - Math.hypot(dx, dy));
    const density = dot * (right ? .96 : .63) * a / 255 * g / 230;
    return [nearby[0] * (1 - weight) + density * weight, nearby[1] * (1 - weight) + r / 480 * weight];
  }
  return owl(x, y);
});

const maria = read('lady-maria');
grid('maria', maria.width, maria.height, 2.5, (x, y) => {
  // Keep the fine diagonal steel edge and suppress black-matte dust around it.
  const blade = x > 32 && x < 680 && Math.abs(y - (1678 - .934 * x)) < 22;
  if (!blade && (x < 495 || y < 22 || y > 2025 || x > 1540 ||
      (y < 184 && (x < 875 || x > 1193)) || (y < 370 && (x < 750 || x > 1210)) ||
      (y < 900 && x < 675) || (y < 716 && x > 1316) ||
      (y > 1670 && x < 935) || (y > 1818 && (x < 948 || x > 1240)))) return [0, 0];
  const [r, g, b, , peak] = sample(maria, x, y);
  const l = r * .28 + g * .58 + b * .14;
  const light = clamp((l - 18) / 207);
  const fine = Math.max(0, peak - l);
  const hat = y < 224 && x > 875 && x < 1193;
  // Keep the feather and rim separate from the very dark noise on the matte.
  if (hat && (l < 18 && peak < 30 || y < 94 && (x < 1035 || x > 1142))) return [0, 0];
  const density = blade ? clamp((l + .6 * fine - 11) / (x > 545 ? 79 : 125))
    : hat ? Math.pow(clamp((l - 12) / 162), .71) + fine / 410
    : Math.pow(light, .84) + fine / 970;
  return [density, (l - 128) / 135];
});
