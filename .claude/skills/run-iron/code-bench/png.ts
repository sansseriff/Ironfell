import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { inflateSync } from "node:zlib";

export type PngImage = { w: number; h: number; bpp: number; data: Uint8Array };

const PNG_SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

/** Decode an 8-bit non-interlaced RGB/RGBA PNG from bytes. */
export function decodePng(bytes: Buffer | Uint8Array): PngImage {
  const buf = Buffer.isBuffer(bytes) ? bytes : Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  assert.ok(buf.length >= 8 && buf.subarray(0, 8).equals(PNG_SIG), "invalid PNG header");
  let o = 8, w = 0, h = 0, depth = 0, ct = 0, interlace = 0;
  const idat: Buffer[] = [];
  while (o + 12 <= buf.length) {
    const len = buf.readUInt32BE(o);
    assert.ok(o + 12 + len <= buf.length, "truncated PNG chunk");
    const tag = buf.toString("ascii", o + 4, o + 8), chunk = buf.subarray(o + 8, o + 8 + len);
    if (tag === "IHDR") {
      assert.ok(len >= 13, "truncated PNG IHDR");
      w = chunk.readUInt32BE(0); h = chunk.readUInt32BE(4); depth = chunk[8]; ct = chunk[9]; interlace = chunk[12];
    } else if (tag === "IDAT") idat.push(chunk);
    else if (tag === "IEND") break;
    o += 12 + len;
  }
  const bpp = ct === 6 ? 4 : ct === 2 ? 3 : 0;
  assert.ok(bpp && w > 0 && h > 0 && depth === 8 && interlace === 0, `unsupported PNG ${w}x${h} depth=${depth} colorType=${ct} interlace=${interlace}`);
  const raw = inflateSync(Buffer.concat(idat)), stride = w * bpp, data = new Uint8Array(h * stride);
  assert.ok(raw.length >= h * (stride + 1), `truncated PNG scanlines (${raw.length} < ${h * (stride + 1)})`);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], src = y * (stride + 1) + 1, dst = y * stride;
    assert.ok(f <= 4, `unsupported PNG filter=${f}`);
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? data[dst + i - bpp] : 0;
      const b = y > 0 ? data[dst - stride + i] : 0;
      const c = y > 0 && i >= bpp ? data[dst - stride + i - bpp] : 0;
      const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c);
      const p = f === 0 ? 0 : f === 1 ? a : f === 2 ? b : f === 3 ? (a + b) >> 1 : pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      data[dst + i] = (raw[src + i] + p) & 255;
    }
  }
  return { w, h, bpp, data };
}

export const readPng = (path: string): PngImage => decodePng(readFileSync(path));
