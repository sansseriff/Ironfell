// Do the two views in paths.js agree? The grid writes a distance in a cell; the queue writes the distance of the same cell.
import { compile, wire } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { readFileSync } from 'node:fs';
const src = readFileSync('/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/benchmarks/pair/scenes/paths.js', 'utf8');
const text = process.argv[2] ? src.replace('dist.get(at) + cost(i)', 'dist.get(at) + cost(i) + (dy ? 2 : 0)') : src; if (process.argv[2] && text === src) throw 'no change';
const m = wire(compile(text), { a: 0 }), C = 26; m.flush();
let last = '', bad = 0, pairs = 0, steps = 0; const cells = new Set<string>(), first: string[] = [];
for (let n = 0; n <= 4000; n++) {
  m.set({ a: n / 4000 }); const f: any = m.flush(); if (f.errors) throw f.errors[0];
  const r: any = m.records, note = r.get('note')['text.content'] + r.get('queue')['text.content'] + [...r].filter(([k]: any) => /-text$/.test(k)).map(([, v]: any) => v['text.content']).join();
  if (note === last) continue; last = note; steps++;
  let wrong = false;
  for (const [k, v] of r) { const q = /^(\d+)-text$/.exec(k); if (!q) continue; const [, d, x, y] = /(\d+) at \((\d+), (\d+)\)/.exec(v['text.content'])!; const grid = r.get('d' + q[1])['text.content']; pairs++;
    if (grid !== d) { wrong = true; cells.add(q[1]); if (first.length < 3) first.push(`step ${steps}: cell (${x}, ${y}) says ${grid} in the grid and ${d} in the queue`); } }
  if (wrong) bad++;
}
console.log({ steps, pairs, stepsThatDisagree: bad, cells: cells.size, first });
