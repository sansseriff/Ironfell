/**
 * Pure measurements for the design probes: ink bounds in a decoded PNG, colour
 * distance, hue and contrast, box overflow and sibling overlap, and the verdict
 * vocabulary every probe reports in. No browser, no Iron: design-probes.test.ts
 * runs these on synthetic images.
 */
import type { PngImage } from "../png";

export type RGB = [number, number, number];
/** [x0, y0, x1, y1], x1/y1 exclusive for pixel boxes, composition px for layout boxes. */
export type Box = [number, number, number, number];

/**
 * What a probe concluded, kept apart so a failure points at the right owner:
 * - ok: measured and as expected
 * - gap-api: the public SDK has no way to say it (or refuses it)
 * - gap-docs: it works, but nothing in the agent's prompt/d.ts says so
 * - bug-layout: the layout engine allocated the wrong box
 * - bug-component: the box is right but the component draws outside it or ignores it
 * - bug-render: the document is right but the pixels are not
 * - observed: a measured fact with no pass/fail (e.g. the default slider hue)
 * - unmeasured: the probe could not get the evidence it needs (says why)
 * - error: the probe itself threw
 */
export type Verdict = "ok" | "gap-api" | "gap-docs" | "bug-layout" | "bug-component" | "bug-render" | "observed" | "unmeasured" | "error";

export interface Finding {
  id: string;
  concern: "slider-colour" | "theme-tokens" | "flex-usage" | "flex-sizing";
  verdict: Verdict;
  summary: string;
  evidence?: Record<string, unknown>;
}

export function pixel(img: PngImage, x: number, y: number): RGB {
  const xi = Math.min(img.w - 1, Math.max(0, Math.floor(x))), yi = Math.min(img.h - 1, Math.max(0, Math.floor(y)));
  const o = (yi * img.w + xi) * img.bpp;
  return [img.data[o], img.data[o + 1], img.data[o + 2]];
}

export const distance = (a: RGB, b: RGB) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

/** The modal colour of a box (4-bit quantised, so antialiasing does not split it), as the bucket's mean. */
export function modalColour(img: PngImage, box: Box, skip?: RGB, tol = 24): RGB | null {
  const [x0, y0, x1, y1] = clampBox(img, box);
  const buckets = new Map<number, { n: number; s: [number, number, number] }>();
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    const c = pixel(img, x, y);
    if (skip && distance(c, skip) <= tol) continue;
    const k = ((c[0] >> 4) << 8) | ((c[1] >> 4) << 4) | (c[2] >> 4);
    const b = buckets.get(k) ?? { n: 0, s: [0, 0, 0] };
    b.n++; b.s[0] += c[0]; b.s[1] += c[1]; b.s[2] += c[2];
    buckets.set(k, b);
  }
  let best: { n: number; s: [number, number, number] } | null = null;
  for (const b of buckets.values()) if (!best || b.n > best.n) best = b;
  return best ? [Math.round(best.s[0] / best.n), Math.round(best.s[1] / best.n), Math.round(best.s[2] / best.n)] : null;
}

/**
 * The colour small text is drawn in: among the pixels unlike `bg`, the middle
 * of the `share` that stand out most against it. Antialiased edges, which
 * outnumber a 12 px label's covered pixels and spread over many shades, blend
 * towards `bg` and never stand out more than the core does.
 */
export function textColour(img: PngImage, box: Box, bg: RGB, share = 0.1, tol = 24): RGB | null {
  const [x0, y0, x1, y1] = clampBox(img, box);
  const ink: { c: RGB; k: number }[] = [];
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    const c = pixel(img, x, y);
    if (distance(c, bg) > tol) ink.push({ c, k: contrast(c, bg) });
  }
  if (ink.length < 3) return null;
  ink.sort((a, b) => b.k - a.k);
  return ink[Math.floor((ink.length * share) / 2)].c;
}

/** Pixel bounds of everything unlike `bg` (by more than `tol`) inside `box` (default: the whole image). */
export function inkBounds(img: PngImage, bg: RGB, box?: Box, tol = 24): Box | null {
  const [x0, y0, x1, y1] = clampBox(img, box ?? [0, 0, img.w, img.h]);
  let a = Infinity, b = Infinity, c = -Infinity, d = -Infinity;
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
    if (distance(pixel(img, x, y), bg) > tol) { a = Math.min(a, x); b = Math.min(b, y); c = Math.max(c, x + 1); d = Math.max(d, y + 1); }
  }
  return Number.isFinite(a) ? [a, b, c, d] : null;
}

function clampBox(img: PngImage, [x0, y0, x1, y1]: Box): Box {
  return [Math.max(0, Math.floor(x0)), Math.max(0, Math.floor(y0)), Math.min(img.w, Math.ceil(x1)), Math.min(img.h, Math.ceil(y1))];
}

/** How far `ink` runs outside `box` on each side (0 when inside). */
export function overflow(box: Box, ink: Box): { left: number; top: number; right: number; bottom: number; max: number } {
  const left = Math.max(0, box[0] - ink[0]), top = Math.max(0, box[1] - ink[1]);
  const right = Math.max(0, ink[2] - box[2]), bottom = Math.max(0, ink[3] - box[3]);
  return { left, top, right, bottom, max: Math.max(left, top, right, bottom) };
}

export function intersection(a: Box, b: Box): Box | null {
  const r: Box = [Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.min(a[2], b[2]), Math.min(a[3], b[3])];
  return r[2] > r[0] && r[3] > r[1] ? r : null;
}

export const area = (b: Box | null) => (b ? (b[2] - b[0]) * (b[3] - b[1]) : 0);
export const grow = (b: Box, by: { left: number; top: number; right: number; bottom: number }): Box => [b[0] - by.left, b[1] - by.top, b[2] + by.right, b[3] + by.bottom];

/** Pairs of named boxes that overlap by more than `minArea` px². */
export function overlaps(items: { id: string; box: Box }[], minArea = 1): { a: string; b: string; at: Box; area: number }[] {
  const out: { a: string; b: string; at: Box; area: number }[] = [];
  for (let i = 0; i < items.length; i++) for (let j = i + 1; j < items.length; j++) {
    const at = intersection(items[i].box, items[j].box);
    if (at && area(at) > minArea) out.push({ a: items[i].id, b: items[j].id, at, area: area(at) });
  }
  return out;
}

/** '#rrggbb' / '#rrggbbaa', [r, g, b(, a)] in 0..1 (Iron's resolved colours) or 0..255, or { rgba }. */
export function toRgb(v: unknown): RGB | null {
  if (typeof v === "string") {
    const m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(v.trim());
    return m ? [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16)) as RGB : null;
  }
  if (v && typeof v === "object" && !Array.isArray(v) && "rgba" in (v as object)) return toRgb((v as { rgba: unknown }).rgba);
  if (Array.isArray(v) && v.length >= 3 && v.slice(0, 3).every((x) => typeof x === "number" && Number.isFinite(x))) {
    const unit = v.slice(0, 3).every((x) => x <= 1);
    return v.slice(0, 3).map((x) => Math.round(unit ? x * 255 : x)) as RGB;
  }
  return null;
}

export const hex = (c: RGB) => "#" + c.map((x) => x.toString(16).padStart(2, "0")).join("");

/** Hue in degrees (NaN for greys) and HSL saturation, for naming what a default looks like. */
export function hue(c: RGB): { h: number; s: number; l: number } {
  const [r, g, b] = c.map((x) => x / 255);
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, d = max - min;
  if (d < 1e-6) return { h: NaN, s: 0, l };
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s, l };
}

export function hueName(c: RGB): string {
  const { h, s, l } = hue(c);
  if (Number.isNaN(h) || s < 0.15) return l > 0.85 ? "white" : l < 0.15 ? "black" : "grey";
  if (h < 15 || h >= 345) return "red";
  if (h < 45) return l < 0.45 ? "brown" : "orange";
  if (h < 70) return "yellow";
  if (h < 165) return "green";
  if (h < 200) return "cyan";
  if (h < 260) return "blue";
  if (h < 300) return "violet";
  return "pink";
}

/** WCAG 2 contrast ratio. */
export function contrast(a: RGB, b: RGB): number {
  const lum = (c: RGB) => {
    const [r, g, bl] = c.map((x) => { const v = x / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Within `tol` (RGB distance): blending and colour management move a flat fill a few units. */
export const near = (a: RGB | null, b: RGB | null, tol = 18) => !!a && !!b && distance(a, b) <= tol;
