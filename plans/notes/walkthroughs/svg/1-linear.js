import { el, set, tween, wait } from './lib.js';
const A = [7, 2, 11, 8, 6, 3, 9, 5], want = 9, X = (i) => 60 + i * 62, Y = 120;
const boxes = A.map((v, i) => { const g = el('g', { x: X(i), y: Y }); el('rect', { width: 52, height: 52, rx: 6, fill: '#334155' }, g); el('text', { x: 26, y: 26, text: v, fill: '#fff' }, g); return g; });
const arrow = el('text', { x: X(0) + 26, y: Y - 18, text: 'i ▾', fill: '#0284c7' }), note = el('text', { x: 60, y: 230, start: 1, fill: '#334155' });
const paint = (g, fill) => set(g.firstChild, { fill });
export async function run() {
  for (let i = 0; i < A.length; i++) {
    if (i) await tween([[arrow, { x: X(i) + 26 }]], 300); /*! ! !*/
    paint(boxes[i], '#ea580c'); /*!*/
    set(note, { text: `Is ${A[i]} what we look for (${want})?` });
    await wait(400); /*!*/
    if (A[i] === want) { paint(boxes[i], '#16a34a'); /*!*/ set(note, { text: `Found ${want} at ${i}.` }); return; }
    paint(boxes[i], '#cbd5e1'); /*!*/
  }
}
