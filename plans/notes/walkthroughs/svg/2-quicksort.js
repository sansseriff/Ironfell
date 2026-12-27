import { el, set, tween, wait } from './lib.js';
const first = [7, 2, 11, 8, 6, 3, 12, 5, 9, 1], n = first.length, X = (i) => 60 + i * 62, Y = 120;
const range = el('rect', { x: X(0) - 6, y: Y - 6, width: n * 62 + 2, height: 64, rx: 9, fill: '#e0f2fe', opacity: 0 });
const boxes = first.map((v, i) => { const g = el('g', { x: X(i), y: Y }); el('rect', { width: 52, height: 52, rx: 6, fill: '#334155' }, g); el('text', { x: 26, y: 26, text: v, fill: '#fff' }, g); return Object.assign(g, { v }); });
const arrows = ['i', 'j'].map((c, m) => el('text', { x: X(0) + 18 + 16 * m, y: Y - 18, text: c + ' ▾', fill: ['#0284c7', '#ea580c'][m], opacity: 0 }));
const note = el('text', { x: 60, y: 230, start: 1, fill: '#334155' }), at = [...boxes], frames = [];
const paint = (g, fill) => set(g.firstChild, { fill });
async function push(lo, hi) {
  const g = el('g', { x: 740, y: 320 - frames.length * 30, opacity: 0 });
  el('rect', { width: 150, height: 26, rx: 5, fill: '#0284c7' }, g); el('text', { x: 75, y: 13, text: `sort(${lo}, ${hi})`, fill: '#fff' }, g);
  if (frames.length) set(frames.at(-1).firstChild, { fill: '#94a3b8' }); /*!*/
  frames.push(g);
  await tween([[g, { opacity: 1 }], [range, { x: X(lo) - 6, width: (hi - lo + 1) * 62 + 2, opacity: 1 }]], 300); /*! ! ! !*/
}
async function pop() {
  const g = frames.pop();
  await tween([[g, { opacity: 0 }]], 300); /*! !*/
  g.remove(); /*!*/
  if (frames.length) set(frames.at(-1).firstChild, { fill: '#0284c7' }); /*!*/
}
const point = (m, i) => [arrows[m], { x: X(i) + 18 + 16 * m, opacity: 1 }];
async function swap(a, b) {
  [at[a], at[b]] = [at[b], at[a]];
  if (a === b) return; /*!*/
  at[a].parentNode.append(at[a], at[b]); /*!*/
  await tween([[at[a], { x: X(a), y: Y }], [at[b], { x: X(b), y: Y }]], 500, (now, from, to, u) => { now.y -= Math.sin(Math.PI * u) * Math.sign(to.x - from.x) * Math.min(48, Math.abs(to.x - from.x) / 4); }); /*! ! ! !*/
}
async function sort(lo, hi) {
  if (lo > hi) return;
  await push(lo, hi); /*!*/
  if (lo === hi) { paint(at[lo], '#16a34a'); /*!*/ set(note, { text: 'One value is sorted.' }); await wait(400); /*!*/ await pop(); /*!*/ return; }
  const pivot = at[hi];
  let i = lo;
  paint(pivot, '#7c3aed'); /*!*/
  set(note, { text: `The pivot is ${pivot.v}.` });
  await tween([point(0, i), point(1, lo)], 300); /*! ! !*/
  for (let j = lo; j < hi; j++) {
    if (j > lo) await tween([point(1, j)], 250); /*! ! !*/
    const g = at[j], yes = g.v <= pivot.v;
    paint(g, yes ? '#0284c7' : '#ea580c'); /*!*/
    set(note, { text: `${g.v} ≤ ${pivot.v}? ${yes ? 'Yes: it goes left.' : 'No: it stays.'}` });
    await wait(400); /*!*/
    if (yes) { await swap(i, j); /*!*/ i++; await tween([point(0, i)], 200); /*! ! !*/ }
    paint(g, '#334155'); /*!*/
  }
  set(note, { text: `${pivot.v} goes between them.` });
  await swap(i, hi); /*!*/
  paint(pivot, '#16a34a'); /*!*/
  await tween([[arrows[0], { opacity: 0 }], [arrows[1], { opacity: 0 }]], 200); /*! ! !*/
  await sort(lo, i - 1);
  await sort(i + 1, hi);
  await pop(); /*!*/
}
export async function run() { await sort(0, n - 1); await tween([[range, { opacity: 0 }]], 300); /*! ! !*/ set(note, { text: 'Sorted.' }); return at.map((g) => g.v); }
