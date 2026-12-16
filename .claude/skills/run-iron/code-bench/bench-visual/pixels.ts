/**
 * PNG hygiene and pixel measurements for the visual diagnosis benchmark.
 *
 * - `scrub` re-encodes a capture with only IHDR, IDAT and IEND, so no text, time or
 *   colour-profile chunk can carry anything about the case.
 * - `rays` finds the ray colour's pixels: the harness's check that a picture really shows
 *   where the light lands (dry mode, against `featuresOf`) and that the final render's
 *   spot is centred (scoring). Measured in PNG px, the space citations use.
 */
import { deflateSync } from "node:zlib";
import { decodePng, type PngImage } from "../png";

const SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; }
  return t;
})();
const crc32 = (b: Buffer) => { let c = 0xffffffff; for (const x of b) c = CRC[(c ^ x) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
const chunk = (tag: string, data: Buffer) => {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(tag, "ascii"), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
};

export function encodePng(img: PngImage): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(img.w, 0); ihdr.writeUInt32BE(img.h, 4);
  ihdr[8] = 8; ihdr[9] = img.bpp === 4 ? 6 : 2; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
  const stride = img.w * img.bpp, raw = Buffer.alloc(img.h * (stride + 1));
  for (let y = 0; y < img.h; y++) raw.set(img.data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1);
  return Buffer.concat([SIG, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

/** Pixels only: decode and re-encode. */
export const scrub = (png: Uint8Array) => encodePng(decodePng(png));

export function chunkTags(png: Uint8Array): string[] {
  const b = Buffer.from(png), out: string[] = [];
  for (let o = 8; o + 12 <= b.length; ) { const len = b.readUInt32BE(o); out.push(b.toString("ascii", o + 4, o + 8)); o += 12 + len; }
  return out;
}

/** Pixels of the ray colour (#e03131 and its antialiased blends over white). */
export function rays(img: PngImage): { count: number; centroid: [number, number] | null; box: [number, number, number, number] | null } {
  let n = 0, sx = 0, sy = 0, x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let y = 0; y < img.h; y++) for (let x = 0; x < img.w; x++) {
    const o = (y * img.w + x) * img.bpp, r = img.data[o], g = img.data[o + 1], b = img.data[o + 2];
    const a = img.bpp === 4 ? img.data[o + 3] : 255;
    if (a < 128 || r < 170 || r - g < 70 || r - b < 70 || Math.abs(g - b) > 40) continue;
    n++; sx += x; sy += y;
    x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x + 1); y1 = Math.max(y1, y + 1);
  }
  return n ? { count: n, centroid: [sx / n, sy / n], box: [x0, y0, x1, y1] } : { count: 0, centroid: null, box: null };
}
