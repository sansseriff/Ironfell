/**
 * Pixel evidence (pixels.ts) on synthetic images, then on the dry run's captures when
 * they exist (ignored .agents/bench/first-a-dry; skipped otherwise):
 *
 *   cd .claude/skills/run-iron/code-bench/bench-a && bun test ./pixels.test.ts
 */
import { describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import type { PngImage } from "../png";
import { compare, pixelEvidence, seedBoxes } from "./pixels";

type RGB = [number, number, number];
const W = 400, H = 200;
const blank = (bg: RGB = [255, 255, 255]): PngImage => {
  const data = new Uint8Array(W * H * 3);
  for (let i = 0; i < W * H; i++) data.set(bg, i * 3);
  return { w: W, h: H, bpp: 3, data };
};
const rect = (img: PngImage, x0: number, y0: number, w: number, h: number, c: RGB) => {
  for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) img.data.set(c, (y * W + x) * 3);
  return img;
};
/** A sloped 1 px line, like a ray, from (x0, y0) to (x1, y1). */
const line = (img: PngImage, x0: number, y0: number, x1: number, y1: number, c: RGB) => {
  for (let x = x0; x <= x1; x++) rect(img, x, Math.round(y0 + ((y1 - y0) * (x - x0)) / (x1 - x0)), 1, 1, c);
  return img;
};
const GREEN: RGB = [40, 200, 90], INK: RGB = [30, 30, 30];
/** A "seed diagram" on the left, and a new view on the right with a fan of rays to a spot at `spot`. */
const scene = (spot: number, bg?: RGB, c: RGB = GREEN) => {
  const img = rect(blank(bg), 20, 60, 120, 6, INK);
  rect(img, 220, 40, 3, 120, INK); // the new view's lens: stays put
  for (const y of [60, 80, 100, 120, 140]) line(img, 222, y, 380, spot, c);
  return img;
};

describe("compare", () => {
  test("rays that converge somewhere else visibly move, whatever their colour or background", () => {
    expect(compare(scene(100), scene(130)).verdict).toBe("moves");
    expect(compare(scene(100, [20, 22, 28], [250, 240, 120]), scene(130, [20, 22, 28], [250, 240, 120])).verdict).toBe("moves");
  });
  test("a one-pixel shift is sub-pixel jitter, not motion", () => {
    expect(compare(scene(100), scene(101)).verdict).toBe("subpixel");
  });
  test("glyph-sized changes (a readout's digits) are not motion", () => {
    const a = rect(scene(100), 300, 10, 2, 10, INK), b = rect(rect(scene(100), 300, 10, 8, 2, INK), 306, 10, 2, 10, INK);
    expect(compare(a, b).verdict).toBe("glyphs");
  });
  test("a view whose whole content slides rigidly is flagged, not counted", () => {
    const view = (dy: number) => {
      const img = blank();
      rect(img, 200, 150 + dy, 190, 3, INK); // ground plane
      line(img, 200, 100 + dy, 380, 100 + dy, GREEN);
      return rect(img, 380, 92 + dy, 10, 16, INK);
    };
    const m = compare(view(0), view(-3));
    expect(m.verdict).toBe("shifted");
    expect(m.regions.find((r) => r.shift)?.shift).toEqual([0, -3]);
  });
  test("changes inside the seed's diagrams are excluded", () => {
    const a = scene(100), b = rect(scene(100), 20, 80, 120, 6, INK);
    expect(compare(a, b).verdict).toBe("moves");
    expect(compare(a, b, seedBoxes(rect(blank(), 20, 60, 120, 30, INK))).verdict).toBe("static");
  });
});

const DRY = resolve(import.meta.dir, "../../../../../.agents/bench/first-a-dry");
describe.skipIf(!existsSync(resolve(DRY, "oracle-drawn/final.png")))("the dry run's captures", () => {
  const ev = (v: string) => pixelEvidence(resolve(DRY, v));
  test("the drawn elevation moves with L2 and with the beam", () => {
    const e = ev("oracle-drawn");
    expect([e.L2.verdict, e.beam.verdict, e.synced]).toEqual(["moves", "moves", true]);
  });
  test("the side embed's rays barely move: only its caption changes", () => {
    const e = ev("oracle-embed");
    expect(e.L2.verdict).toBe("glyphs");
    expect(e.beam.verdict).toBe("subpixel");
    expect(e.synced).toBe(false);
  });
  test("static controls never move", () => {
    expect(ev("static-side").synced).toBe(false);
    expect(ev("none").manual.join()).toMatch(/nothing new/);
    const top = ev("top-copy");
    expect([top.L2.verdict, top.beam.verdict, top.synced]).toEqual(["static", "moves", false]);
  });
  test("an embed that reframes is sent to review, and a clobbered seed diagram is reported", () => {
    const e = ev("clobber");
    expect(e.L2.verdict).toBe("shifted");
    expect(e.manual.join()).toMatch(/seed diagram visibly changed/);
  });
});
