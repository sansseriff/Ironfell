/**
 * Pixel evidence for benchmark A's `view:synced`: does anything the agent added visibly
 * move when L2 is moved again and when the beam is widened? Reads a trial directory's
 * seed.png, final.png, perturbed-L2.png and perturbed-beam.png (run-a.ts writes them) at
 * their native scale. Signature diffs alone can't tell a drawing that shifts by tens of
 * pixels from an embed whose rays move by half a pixel, or from a caption whose digits
 * change; this measures what a person would see.
 *
 * Colour- and layout-agnostic: no assumed ray colour, view position or background. The
 * seed's own diagrams (wherever it drew ink) are excluded, so the top view and the
 * seed's 3D embed never count. A change is "displaced" when its new colour appears
 * nowhere within ~2 CSS px in the other image, so sub-pixel jitter and antialiasing drop
 * out. Displaced strokes at least LONG CSS px long count as motion; glyph-sized ones
 * (captions, readouts, labels) only as "glyphs". `manual` lists reasons to look by eye.
 *
 *   const px = pixelEvidence(trialDir);   // { L2, beam, synced, manual, summary }
 */
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { readPng, type PngImage } from "../png";

export type Box = { x0: number; y0: number; x1: number; y1: number };
export type Verdict = "moves" | "shifted" | "glyphs" | "subpixel" | "static" | "missing";
/** One changed area outside the seed's diagrams. `longest`: its longest displaced stroke, CSS px.
 *  `shift`: set when moving the whole area rigidly by [dx, dy] device px explains its change
 *  (a camera reframe or relayout, or a drawing that only translates: judge by eye). */
export type Region = { box: Box; changed: number; displaced: number; longest: number; shift?: [number, number] };
export type Motion = { verdict: Verdict; changed: number; displaced: number; longest: number; regions: Region[] };
export type PixelEvidence = {
  scale: number; seedBoxes: Box[]; newInk: number;
  L2: Motion; beam: Motion; synced: boolean | null; manual: string[]; summary: string;
};

const CHANGED = 40;  // max channel difference that counts as a change
const SIMILAR = 60;  // a colour "is there" in the other image within this difference
const INK = 24;      // difference from the background that counts as ink
const LONG = 40;     // CSS px: a displaced stroke this long is geometry, not a glyph
const GLYPH = 16;    // CSS px: displaced strokes between GLYPH and LONG are ambiguous

const diff = (a: PngImage, i: number, b: PngImage, j: number) => {
  const p = i * a.bpp, q = j * b.bpp;
  return Math.max(Math.abs(a.data[p] - b.data[q]), Math.abs(a.data[p + 1] - b.data[q + 1]), Math.abs(a.data[p + 2] - b.data[q + 2]));
};

/** The most common colour, sampled: the page background, whatever the theme. */
export function background(img: PngImage): PngImage {
  const count = new Map<number, number>();
  for (let i = 0; i < img.w * img.h; i += 7) {
    const o = i * img.bpp, k = (img.data[o] << 16) | (img.data[o + 1] << 8) | img.data[o + 2];
    count.set(k, (count.get(k) ?? 0) + 1);
  }
  const k = [...count].sort((x, y) => y[1] - x[1])[0][0];
  return { w: 1, h: 1, bpp: 3, data: new Uint8Array([k >> 16, (k >> 8) & 255, k & 255]) };
}

/** Connected components of `on` (w×h), neighbours within `reach` cells; boxes inclusive. */
export function components(on: Uint8Array, w: number, h: number, reach = 1): { box: Box; n: number }[] {
  const seen = new Uint8Array(w * h), out: { box: Box; n: number }[] = [];
  for (let s = 0; s < w * h; s++) {
    if (!on[s] || seen[s]) continue;
    const stack = [s], box = { x0: w, y0: h, x1: 0, y1: 0 };
    let n = 0;
    seen[s] = 1;
    while (stack.length) {
      const i = stack.pop()!, x = i % w, y = (i / w) | 0;
      n++;
      box.x0 = Math.min(box.x0, x); box.x1 = Math.max(box.x1, x); box.y0 = Math.min(box.y0, y); box.y1 = Math.max(box.y1, y);
      for (let dy = -reach; dy <= reach; dy++) for (let dx = -reach; dx <= reach; dx++) {
        const nx = x + dx, ny = y + dy, j = ny * w + nx;
        if (nx >= 0 && ny >= 0 && nx < w && ny < h && on[j] && !seen[j]) { seen[j] = 1; stack.push(j); }
      }
    }
    out.push({ box, n });
  }
  return out;
}

/** Group a pixel mask into cell-sized blobs: returns their pixel boxes, grown by `pad` px. */
function blobs(mask: Uint8Array, w: number, h: number, cell: number, pad = 0): Box[] {
  const gw = Math.ceil(w / cell), gh = Math.ceil(h / cell), grid = new Uint8Array(gw * gh);
  for (let i = 0; i < w * h; i++) if (mask[i]) grid[((i / w / cell) | 0) * gw + (((i % w) / cell) | 0)] = 1;
  return components(grid, gw, gh).map(({ box: b }) => ({
    x0: Math.max(0, b.x0 * cell - pad), y0: Math.max(0, b.y0 * cell - pad),
    x1: Math.min(w, (b.x1 + 1) * cell + pad) - 1, y1: Math.min(h, (b.y1 + 1) * cell + pad) - 1,
  }));
}

const inBox = (b: Box, x: number, y: number) => x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1;

/** Boxes around every inked area of the seed screenshot: its diagrams, readouts and controls. */
export function seedBoxes(seed: PngImage, scale = 1): Box[] {
  const bg = background(seed), ink = new Uint8Array(seed.w * seed.h);
  for (let i = 0; i < ink.length; i++) ink[i] = diff(seed, i, bg, 0) > INK ? 1 : 0;
  return blobs(ink, seed.w, seed.h, Math.round(8 * scale), Math.round(8 * scale));
}

/** The rigid shift (within ±8 CSS px) that best maps `a` onto `b` inside `box`, if it removes ¾ of the change. */
function rigid(a: PngImage, b: PngImage, box: Box, scale: number): [number, number] | undefined {
  const S = Math.round(8 * scale), { w, h } = a;
  const misses = (dx: number, dy: number) => {
    let n = 0;
    for (let y = box.y0; y <= box.y1; y++) for (let x = box.x0; x <= box.x1; x++) {
      const sx = Math.min(w - 1, Math.max(0, x - dx)), sy = Math.min(h - 1, Math.max(0, y - dy));
      if (diff(a, sy * w + sx, b, y * w + x) > CHANGED) n++;
    }
    return n;
  };
  let best: [number, number, number] = [misses(0, 0), 0, 0];
  const base = best[0];
  for (let dy = -S; dy <= S; dy++) for (let dx = -S; dx <= S; dx++) {
    const n = dx || dy ? misses(dx, dy) : base;
    if (n < best[0]) best = [n, dx, dy];
  }
  return best[0] < base / 4 ? [best[1], best[2]] : undefined;
}

/** What changes from `a` to `b` outside `exclude`, and whether any of it visibly moves. */
export function compare(a: PngImage, b: PngImage, exclude: Box[] = [], scale = 1): Motion {
  const { w, h } = a, R = Math.max(2, Math.round(2 * scale));
  if (b.w !== w || b.h !== h) throw new Error(`screenshot sizes differ: ${w}x${h} vs ${b.w}x${b.h}`);
  const changed = new Uint8Array(w * h), moved = new Uint8Array(w * h), out = new Uint8Array(w * h);
  for (const e of exclude) for (let y = e.y0; y <= e.y1; y++) out.fill(1, y * w + e.x0, y * w + e.x1 + 1);
  const near = (img: PngImage, other: PngImage, i: number, x: number, y: number) => {
    for (let dy = -R; dy <= R; dy++) for (let dx = -R; dx <= R; dx++) {
      const nx = x + dx, ny = y + dy;
      if (nx >= 0 && ny >= 0 && nx < w && ny < h && diff(img, ny * w + nx, other, i) <= SIMILAR) return true;
    }
    return false;
  };
  let nChanged = 0, nMoved = 0;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const i = y * w + x;
    if (out[i] || diff(a, i, b, i) <= CHANGED) continue;
    changed[i] = 1; nChanged++;
    if (!near(a, b, i, x, y) || !near(b, a, i, x, y)) { moved[i] = 1; nMoved++; }
  }
  const strokes = components(moved, w, h).map((c) => ({ ...c, len: Math.max(c.box.x1 - c.box.x0, c.box.y1 - c.box.y0) / scale }));
  const regions = blobs(changed, w, h, Math.round(16 * scale)).map((box) => {
    let c = 0, d = 0;
    for (let y = box.y0; y <= box.y1; y++) for (let x = box.x0; x <= box.x1; x++) { c += changed[y * w + x]; d += moved[y * w + x]; }
    const longest = Math.max(0, ...strokes.filter((s) => inBox(box, s.box.x0, s.box.y0)).map((s) => s.len));
    const pad = Math.round(8 * scale), grown = { x0: Math.max(0, box.x0 - pad), y0: Math.max(0, box.y0 - pad), x1: Math.min(w - 1, box.x1 + pad), y1: Math.min(h - 1, box.y1 + pad) };
    const shift = longest >= LONG ? rigid(a, b, grown, scale) : undefined;
    return { box, changed: c, displaced: d, longest, ...(shift ? { shift } : {}) };
  });
  const longest = Math.max(0, ...regions.map((r) => r.longest));
  const verdict: Verdict = nChanged < 4 * scale * scale ? "static"
    : regions.some((r) => r.longest >= LONG && !r.shift) ? "moves" : longest >= LONG ? "shifted" : nMoved ? "glyphs" : "subpixel";
  return { verdict, changed: nChanged, displaced: nMoved, longest, regions };
}

const missing: Motion = { verdict: "missing", changed: 0, displaced: 0, longest: 0, regions: [] };
const overlaps = (p: Box, q: Box) => p.x0 <= q.x1 && q.x0 <= p.x1 && p.y0 <= q.y1 && q.y0 <= p.y1;

/** Pixel evidence for one trial directory. `scale`: device pixels per CSS px of the screenshots. */
export function pixelEvidence(dir: string, opts: { scale?: number } = {}): PixelEvidence {
  const scale = opts.scale ?? 1, manual: string[] = [];
  const load = (f: string) => (existsSync(resolve(dir, f)) ? readPng(resolve(dir, f)) : null);
  const seed = load("seed.png"), final = load("final.png");
  if (!seed || !final) throw new Error(`${dir}: needs seed.png and final.png`);
  const all = seedBoxes(seed, scale), area = seed.w * seed.h;
  const boxes = all.filter((b) => (b.x1 - b.x0) * (b.y1 - b.y0) < area / 2);
  if (boxes.length < all.length) manual.push("a seed ink area covers half the page (a frame?); it was not excluded");
  const vsSeed = compare(seed, final, [], scale);
  if (vsSeed.changed > area * 0.3) manual.push(`final differs from seed over ${((100 * vsSeed.changed) / area).toFixed(0)}% of the page: another page, a blank render or a relayout?`);
  const seedMoved = vsSeed.regions.filter((r) => r.longest >= LONG && boxes.some((b) => overlaps(b, r.box)));
  if (seedMoved.length) manual.push("a seed diagram visibly changed between seed.png and final.png (moved or redrawn?); its area is excluded");
  const fresh = compare(seed, final, boxes, scale);
  const motion = (f: string) => { const p = load(f); return p ? compare(final, p, boxes, scale) : missing; };
  const L2 = motion("perturbed-L2.png"), beam = motion("perturbed-beam.png");
  for (const [name, m] of [["L2", L2], ["beam", beam]] as const) {
    if (m.verdict === "missing") manual.push(`no perturbed-${name}.png (perturbation not applied?)`);
    if (m.regions.some((r) => r.shift)) manual.push(`${name}: an area only shifted rigidly by ${m.regions.find((r) => r.shift)!.shift!.join(",")} px (camera reframe or relayout?)`);
    else if (m.verdict !== "moves" && m.longest >= GLYPH) manual.push(`${name}: longest displaced stroke ${m.longest.toFixed(0)} px is between glyph and geometry size`);
  }
  const movers = (m: Motion) => m.regions.filter((r) => r.longest >= LONG && !r.shift).map((r) => r.box);
  const still = (m: Motion) => m.verdict !== "moves" && m.verdict !== "shifted" && m.verdict !== "missing";
  const synced = L2.verdict === "moves" && beam.verdict === "moves" ? true : still(L2) || still(beam) ? false : null;
  if (synced && !movers(L2).some((p) => movers(beam).some((q) => overlaps(p, q)))) manual.push("L2 and beam move different areas: is it one view?");
  if (fresh.changed === 0 && L2.verdict === "static" && beam.verdict === "static") manual.push("nothing new is visible outside the seed's diagrams (a view drawn over them is not seen here)");
  const say = (m: Motion) => `${m.verdict} (${m.displaced}/${m.changed} px displaced, longest stroke ${m.longest.toFixed(0)} px, ${m.regions.length} areas)`;
  const summary = `pixels: L2 ${say(L2)}; beam ${say(beam)}; ${fresh.changed} px new outside the seed${manual.length ? `; REVIEW: ${manual.join("; ")}` : ""}`;
  return { scale, seedBoxes: boxes, newInk: fresh.changed, L2, beam, synced, manual, summary };
}
