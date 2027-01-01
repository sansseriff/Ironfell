// Computer Modern for Iron's programs: the outlines of its letters, and where they stand in each formula that a program writes as T`…`.
// MathJax sets them when the lesson is made, and the program only draws them. \class{name}{…} marks a part, which can have its own colour.
import { liteAdaptor } from '@mathjax/src/mjs/adaptors/liteAdaptor.js';
import { RegisterHTMLHandler } from '@mathjax/src/mjs/handlers/html.js';
import { TeX } from '@mathjax/src/mjs/input/tex.js';
import '@mathjax/src/mjs/input/tex/ams/AmsConfiguration.js';
import '@mathjax/src/mjs/input/tex/html/HtmlConfiguration.js';
import { mathjax } from '@mathjax/src/mjs/mathjax.js';
import { SVG } from '@mathjax/src/mjs/output/svg.js';
import { MathJaxTexFont } from '@mathjax/mathjax-tex-font/mjs/svg.js';

const dom = liteAdaptor(); RegisterHTMLHandler(dom);
const doc = mathjax.document('', { InputJax: new TeX({ packages: ['base', 'ams', 'html'] }), OutputJax: new SVG({ fontCache: 'none', fontData: MathJaxTexFont }) });

/** An outline as M, L, Q and C with absolute numbers, one letter and its numbers after another. */
function plain(d: string): string {
  const out: string[] = []; let x = 0, y = 0, sx = 0, sy = 0, cx = 0, cy = 0;
  for (const [, c, rest] of d.matchAll(/([MLHVQTCZ])([^MLHVQTCZ]*)/g)) {
    const n = (rest.match(/-?[\d.]+/g) ?? []).map(Number), size = { M: 2, L: 2, H: 1, V: 1, Q: 4, T: 2, C: 6, Z: 0 }[c]!;
    if (c === 'Z') { out.push('Z'); x = cx = sx; y = cy = sy; continue; }
    for (let i = 0; i < n.length; i += size) {
      const v = n.slice(i, i + size); let qx = x, qy = y;
      if ('MLHV'.includes(c)) { if (c === 'H') x = v[0]; else if (c === 'V') y = v[0]; else [x, y] = v; if (c === 'M') [sx, sy] = v; [qx, qy] = [x, y]; out.push(`${c === 'M' ? c : 'L'}${x} ${y}`); }
      else if (c === 'Q') { [qx, qy, x, y] = v; out.push(`Q${qx} ${qy} ${x} ${y}`); } else if (c === 'T') { qx = 2 * x - cx; qy = 2 * y - cy; [x, y] = v; out.push(`Q${qx} ${qy} ${x} ${y}`); }
      else { [, , qx, qy, x, y] = v; out.push(`C${v.join(' ')}`); }
      cx = qx; cy = qy;
    }
  }
  return out.join('').replace(/([^Z])M/g, '$1ZM').replace(/[^Z]$/, '$&Z');   // Iron fills closed outlines only
}

type Put = [glyph: number, x: number, y: number, scale: number, part: string];
export type Setting = { w: number; up: number; down: number; put: Put[] };
const r1 = (v: number) => Math.round(v * 10) / 10;

export function typeset(formulas: string[]) {
  const glyphs: string[] = [], known = new Map<string, number>();
  const glyph = (d: string) => { let n = known.get(d); if (n === undefined) { n = glyphs.push(d) - 1; known.set(d, n); } return n; };
  const set = (tex: string): Setting => {
    const svg = dom.tags(doc.convert(tex, { display: true }), 'svg')[0], [, top, w, h] = dom.getAttribute(svg, 'viewBox').split(/\s+/).map(Number), put: Put[] = [];
    const walk = (n: any, x: number, y: number, s: number, part: string) => {
      const kind = dom.kind(n); if (kind === '#text') return;
      if (dom.getAttribute(n, 'data-mjx-error')) throw new Error(`${tex}: ${dom.getAttribute(n, 'data-mjx-error')}`);
      for (const [, f, a] of (dom.getAttribute(n, 'transform') ?? '').matchAll(/(translate|scale)\(([^)]*)\)/g)) {
        const v = a.split(/[\s,]+/).map(Number); if (f === 'translate') { x += s * v[0]; y += s * (v[1] ?? 0); } else if (v[1] !== -1) s *= v[0];
      }
      part = dom.getAttribute(n, 'class') || part;
      if (kind === 'path') { const d = plain(dom.getAttribute(n, 'd')); if (d) put.push([glyph(d), r1(x), r1(y), Math.round(s * 1000) / 1000, part]); }
      if (kind === 'rect') { const [a, b, c, e] = ['x', 'y', 'width', 'height'].map((k) => Number(dom.getAttribute(n, k) ?? 0)); put.push([glyph(`M${a} ${b}L${a + c} ${b}L${a + c} ${b + e}L${a} ${b + e}Z`), r1(x), r1(y), s, part]); }
      if (kind === 'text') throw new Error(`${tex}: a letter without an outline`);
      for (const c of dom.childNodes(n)) walk(c, x, y, s, part);
    };
    for (const c of dom.childNodes(svg)) walk(c, 0, 0, 1, '');
    return { w, up: -top, down: h + top, put };
  };
  // Plain words are set by the program itself, from these letters.
  const roman: Record<string, [number, number]> = { ' ': [-1, 250] };
  const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,:;!?\'()/+=-–“”’…'];
  for (const c of letters) { const s = set(`\\text{${c === '…' ? '.' : c}}`); roman[c] = [s.put[0][0], s.w]; }
  const minus = set('-'); roman['−'] = [minus.put[0][0], minus.w];
  const i = set('i'); roman['𝑖'] = [i.put[0][0], i.w]; const e = set('e'); roman['𝑒'] = [e.put[0][0], e.w];
  const settings = Object.fromEntries(formulas.map((f) => [f, set(f)]));
  return { glyphs, roman, settings };
}

/** Every formula that these sources write as T`…`. */
export const formulas = (sources: string[]) => [...new Set(sources.flatMap((s) => [...s.matchAll(/\bT`([^`]+)`/g)].map((m) => m[1])))].sort();
export const typeModule = (sources: string[]) => { const t = typeset(formulas(sources)); return `// Made by type.ts from the formulas in the programs: outlines of Computer Modern (MathJax's TeX font, Apache 2.0), 1000 to an em, y upwards.
export const glyphs = ${JSON.stringify(t.glyphs)};
export const roman = ${JSON.stringify(t.roman)};
export const settings = ${JSON.stringify(t.settings)};
`; };
