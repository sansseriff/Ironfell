import { el, set, tween, wait } from './lib.js';
const first = [4, 10, 3, 5, 1, 8, 7, 9], n = first.length, X = (i) => 60 + i * 62, Y = 70;
const T = (i) => { const d = Math.floor(Math.log2(i + 1)), p = i + 1 - 2 ** d; return { x: 60 + 500 * (p + 0.5) / 2 ** d, y: 190 + d * 58 }; };
const edges = first.map((_, i) => { if (!i) return null; const a = T(i), b = T((i - 1) >> 1); return el('line', { x1: a.x, y1: a.y, x2: b.x, y2: b.y, stroke: '#94a3b8' }); });
const boxes = first.map((v, i) => { const g = el('g', { x: X(i), y: Y }); el('rect', { width: 52, height: 52, rx: 6, fill: '#334155' }, g); el('text', { x: 26, y: 26, text: v, fill: '#fff' }, g); return Object.assign(g, { v }); });
const nodes = first.map((v, i) => { const g = el('g', T(i)); el('circle', { r: 21, fill: '#334155' }, g); el('text', { text: v, fill: '#fff' }, g); return g; });
const note = el('text', { x: 60, y: 30, start: 1, fill: '#334155' }), at = [...boxes], tree = [...nodes];
const paint = (i, fill) => { set(at[i].firstChild, { fill }); set(tree[i].firstChild, { fill }); }; // both views, by hand
async function swap(a, b) {
  [at[a], at[b]] = [at[b], at[a]]; [tree[a], tree[b]] = [tree[b], tree[a]];
  at[a].parentNode.append(at[a], at[b], tree[a], tree[b]); /*!*/
  const over = (now, from, to, u) => { if (from.y === to.y && to.y === Y) now.y -= Math.sin(Math.PI * u) * Math.sign(to.x - from.x) * Math.min(48, Math.abs(to.x - from.x) / 4); }; /*!*/
  await tween([[at[a], { x: X(a), y: Y }], [at[b], { x: X(b), y: Y }], [tree[a], T(a)], [tree[b], T(b)]], 500, over); /*! ! ! ! ! !*/
}
async function sift(i, size) {
  for (;;) {
    const l = 2 * i + 1, r = l + 1;
    if (l >= size) return;
    const c = r < size && at[r].v > at[l].v ? r : l;
    paint(i, '#ea580c'); paint(c, '#0284c7'); /*! !*/
    set(note, { text: `Is ${at[c].v}, the larger child, over ${at[i].v}?` });
    await wait(450); /*!*/
    const down = at[c].v > at[i].v;
    if (down) await swap(i, c); /*!*/
    paint(i, '#334155'); paint(c, '#334155'); /*! !*/
    if (!down) return;
    i = c;
  }
}
export async function run() {
  for (let i = (n >> 1) - 1; i >= 0; i--) await sift(i, n);
  for (let size = n - 1; size > 0; size--) {
    set(note, { text: `${at[0].v} is the largest: it goes last.` });
    await swap(0, size); /*!*/
    set(at[size].firstChild, { fill: '#16a34a' }); /*!*/
    await tween([[tree[size], { opacity: 0 }], [edges[size], { opacity: 0 }]], 300); /*! ! !*/
    await sift(0, size);
  }
  set(at[0].firstChild, { fill: '#16a34a' }); /*!*/
  await tween([[tree[0], { opacity: 0 }]], 300); /*! !*/
  set(note, { text: 'Sorted.' });
  return at.map((g) => g.v);
}
