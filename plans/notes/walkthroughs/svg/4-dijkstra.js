import { el, set, tween, wait } from './lib.js';
const P = { A: [80, 180], B: [210, 80], C: [210, 280], D: [350, 180], E: [480, 80], F: [480, 280], G: [610, 180] };
const E = [['A', 'B', 4], ['A', 'C', 1], ['C', 'B', 2], ['B', 'D', 5], ['C', 'D', 8], ['C', 'F', 10], ['B', 'E', 9], ['D', 'E', 2], ['D', 'F', 3], ['E', 'G', 4], ['F', 'G', 1]];
const lines = new Map(E.map(([a, b, w]) => { const l = el('line', { x1: P[a][0], y1: P[a][1], x2: P[b][0], y2: P[b][1], stroke: '#cbd5e1', 'stroke-width': 2 }); el('text', { x: (P[a][0] + P[b][0]) / 2, y: (P[a][1] + P[b][1]) / 2 - 9, text: w, fill: '#64748b' }); return [a + b, l]; }));
const nodes = new Map(Object.entries(P).map(([k, [x, y]]) => { const g = el('g', { x, y }); el('circle', { r: 22, fill: '#334155' }, g); el('text', { text: k, fill: '#fff' }, g); el('text', { y: 34, text: '∞', fill: '#334155' }, g); return [k, g]; }));
const note = el('text', { x: 60, y: 350, start: 1, fill: '#334155' }), rows = new Map();
const paint = (k, fill) => set(nodes.get(k).firstChild, { fill }), line = (a, b, o) => set(lines.get(a + b) ?? lines.get(b + a), o);
/** The queue's rows go where the queue says. */
async function arrange(queue, dist) {
  const moves = [];
  for (const [k, g] of rows) if (!queue.includes(k)) { rows.delete(k); moves.push([g, { opacity: 0, x: 690 }]); /*! !*/ setTimeout(() => g.remove(), 320); /*!*/ }
  queue.forEach((k, i) => {
    let g = rows.get(k);
    if (!g) { rows.set(k, g = el('g', { x: 720, y: 70 + i * 32, opacity: 0 })); el('rect', { width: 120, height: 27, rx: 5, fill: '#bbf7d0' }, g); el('text', { x: 60, y: 14, fill: '#14532d' }, g); moves.push([g, { opacity: 1 }]); /*!*/ }
    else moves.push([g, { y: 70 + i * 32 }]); /*!*/
    set(g.lastChild, { text: `${k}: ${dist[k]}` });
  });
  await tween(moves, 350); /*! !*/
}
export async function run() {
  const dist = { A: 0 }, from = {}, done = new Set(); let queue = ['A'];
  set(nodes.get('A').lastChild, { text: '0' });
  await arrange(queue, dist); /*!*/
  while (queue.length) {
    const at = queue.shift();
    paint(at, '#f59e0b'); /*!*/
    set(note, { text: `${at} is nearest, ${dist[at]} away: it is settled.` });
    if (from[at]) line(from[at], at, { stroke: '#16a34a', 'stroke-width': 5 }); /*!*/
    await arrange(queue, dist); /*!*/
    for (const [a, b, w] of E) {
      const to = a === at ? b : b === at ? a : null;
      if (!to || done.has(to)) continue;
      const d = dist[at] + w, better = d < (dist[to] ?? Infinity), had = lines.get(a + b);
      set(had, { stroke: better ? '#0284c7' : '#ea580c', 'stroke-width': 5 }); /*!*/
      set(note, { text: `${to} by way of ${at}: ${d}. ${better ? 'Shorter.' : 'No better.'}` });
      await wait(450); /*!*/
      if (better) {
        dist[to] = d; from[to] = at;
        set(nodes.get(to).lastChild, { text: d });
        paint(to, '#0284c7'); /*!*/
        if (!queue.includes(to)) queue.push(to);
        queue.sort((p, q) => dist[p] - dist[q]);
        await arrange(queue, dist); /*!*/
      }
      set(had, { stroke: '#cbd5e1', 'stroke-width': 2 }); /*!*/
    }
    done.add(at); paint(at, '#16a34a'); /*!*/
  }
  set(note, { text: 'Every shortest way is known.' });
  return dist;
}
