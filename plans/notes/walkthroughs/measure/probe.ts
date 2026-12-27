// What the two array scenes do between their steps, read from the model runtime itself (no browser): src-ui/model/live.ts.
import { compile, wire } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { readFileSync } from 'node:fs';
const scene = (n: string) => readFileSync('/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/benchmarks/pair/scenes/' + n + '.js', 'utf8');
for (const [name, steps] of [['quicksort', 0], ['mergesort', 0]] as const) {
  const m = wire(compile(scene(name)), { a: 0 }); const f: any = m.flush(); if (f.errors) throw f.errors[0];
  // Steps: found from the outputs or by trying.
  let N = 0; if (name === 'quicksort') { m.set({ a: 1 }); m.flush(); N = (m.outputs as any).step; }
  else N = 4 * 16 + 1;
  const at = (p: number) => { m.set({ a: Math.min(1, p / N + 1e-9) }); const f: any = m.flush(); if (f.errors) throw f.errors[0]; return new Map([...m.records].map(([k, r]: any) => [k, { x: r['transform2d.x'], y: r['transform2d.y'], fill: r['fill.color'], w: r['size.w'], text: r['text.content'] }])); };
  const hist: Record<string, number> = {}; let together = 0, ex = '';
  for (let k = 0; k < N; k++) {
    const a = at(k), b = at(k + 0.999), who = [...b].filter(([id, r]) => { const o = a.get(id); return o && (Math.abs(o.x - r.x) > 1 || Math.abs(o.y - r.y) > 1 || Math.abs((o.w ?? 0) - (r.w ?? 0)) > 1); }).map(([id]) => id);
    const kinds = [...new Set(who.map((w) => w.replace(/^value/, 'box').replace(/-head$/, '')))]; hist[kinds.length] = (hist[kinds.length] ?? 0) + 1;
    if (kinds.length >= 4 && !ex) ex = k + ': ' + kinds.join(' ');
  }
  console.log(name, 'steps', N, 'things that move in one step → how many steps', hist, 'first of the busiest:', ex, 'items', m.records.size);
}
