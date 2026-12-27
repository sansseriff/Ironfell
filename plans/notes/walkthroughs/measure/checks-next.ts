// Three checks of quicksort, on the ladder's two Irons, and on copies with a fault put in to see that each check catches it.
import { compile, wire } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { readFileSync } from 'node:fs';
import { _ui } from './run';
const D = '/tmp/council59/scaling/ladder/', text = (f: string) => readFileSync(D + f, 'utf8'), makeSteps = new Function(readFileSync('/tmp/council59/scaling/measure/steps-next.js','utf8') + 'return makeSteps;')();

// ---- What Iron would give: a model run in a copy, at any value of an input. 9 lines on top of `wire`. ----
type Item = { key: string; x: number; y: number; w?: number; fill?: string; text?: string; opacity: number };
function trial(source: string, inputs: object) {
  const s = compile(source), m: any = wire((i, ui) => s(i, { ...ui, steps: makeSteps(ui) }), { ...inputs, _ui } as any);
  const look = (change: object) => { m.set(change); const f = m.flush(); if (f.errors) throw new Error(f.errors[0]);
    return { out: m.outputs, items: new Map<string, Item>([...m.records.values()].map((r: any) => [r.key, { key: r.key, x: r['transform2d.x'], y: r['transform2d.y'], w: r['size.w'], fill: r['fill.color'], text: r['text.content'], opacity: r['appearance.opacity'] ?? 1 }])) }; };
  return { look, last: look({}).out.last as number };
}

// ---- What an agent would write. ----
function checks(source: string) {
  const { look, last } = trial(source, { at: 0 }), wrong: Record<string, string[]> = { algorithm: [], picture: [], viewer: [] }, X = (i: number) => 60 + i * 62;
  const kind = (k: string) => k.replace(/^value/, 'box').replace(/^args/, 'call');
  for (let k = 0; k <= last; k++) {
    const { out: { step: s }, items } = look({ at: k });
    // 1. The algorithm: left of i nothing is over the pivot, from i to j nothing is under it. What is done is where it will be at the end.
    if (s.pivot !== undefined) { const p = s.A.find((c: any) => c.id === s.pivot).v; s.A.slice(s.lo, s.j).forEach((c: any, n: number) => { const i = s.lo + n; if (i < s.i ? c.v > p : c.v <= p && !(i === s.j)) wrong.algorithm.push(`step ${k}: ${c.v} at ${i} is on the wrong side of i = ${s.i} (pivot ${p})`); }); }
    const end = [...s.A].sort((a: any, b: any) => a.v - b.v); for (const id of s.done) if (s.A.findIndex((c: any) => c.id === id) !== end.findIndex((c: any) => c.id === id)) wrong.algorithm.push(`step ${k}: a value called done is not in its place`);
    // 2. The picture: each value stands in its cell, with its own number, and one frame is drawn for each call there is.
    s.A.forEach((c: any, i: number) => { const b = items.get('box' + c.id), t = items.get('value' + c.id); if (!b || Math.abs(b.x - X(i)) > 0.5 || t!.text !== String(c.v)) wrong.picture.push(`step ${k}: ${c.v} is in cell ${i} and is drawn at ${b && ((b.x - 60) / 62).toFixed(2)}`); });
    const calls = [...items.values()].filter((i) => i.key.startsWith('call') && i.opacity > 0.5).length; if (calls !== s.stack.length) wrong.picture.push(`step ${k}: ${s.stack.length} calls, ${calls} drawn`);
    // 3. The viewer: no more than one thing happens at once (two values that change places are one), and the words are about what moves.
    if (k < last) {
      const then = look({ at: k + 0.3 }), next = look({ at: k + 1 }), moves = [...then.items.values()].filter((b) => { const a = items.get(b.key); return a && Math.hypot(a.x - b.x, a.y - b.y) > 1; });
      const boxes = moves.filter((m) => m.key.startsWith('box')), things = new Set(moves.map((m) => (kind(m.key).startsWith('box') ? 'boxes' : kind(m.key))));
      if (things.size > 1) wrong.viewer.push(`step ${k}: ${[...things].join(', ')} move at once`);
      if (boxes.length) { const said = then.items.get('note')!.text!, names = boxes.map((b) => items.get(b.key.replace('box', 'value'))!.text!); if (!names.some((n) => new RegExp('\\b' + n + '\\b').test(said))) wrong.viewer.push(`step ${k}: ${names.join(' and ')} change places while the words are "${said}"`); }
    }
  }
  return wrong;
}
const report = (name: string, src: string) => { const w = checks(src); console.log(name); for (const [k, v] of Object.entries(w)) console.log('   ', k.padEnd(10), v.length ? v.length + ' wrong, first: ' + v[0] : 'holds'); return w; };
const fault = (src: string, a: string, b: string) => { if (!src.includes(a)) throw new Error('no ' + a); return src.replace(a, b); };
const today = text('iron-today/2-quicksort.js'), proposed = text('iron-proposed/2-quicksort.js');
const t0 = performance.now(); const one = report('today', today); const ms = performance.now() - t0; report('proposed', proposed);
console.log('one run of all three takes', ms.toFixed(0), 'ms; viewer:', one.viewer.filter((w) => /change places/.test(w)).slice(0, 4), one.viewer.filter((w) => /at once/.test(w)).length, 'at once');
report('FAULT the comparison is >=', fault(today, 'yes = v <= pivot.v', 'yes = v >= pivot.v'));
report('FAULT i is not moved on', fault(today, 'swap(i, j); i++;', 'swap(i, j); i += j % 2;'));
report('FAULT the boxes keep the places of the start', fault(today, 'const from = ui.derived(() => step().A.findIndex((c) => c.id === id))', 'const from = ui.derived(() => steps[0].A.findIndex((c) => c.id === id))'));
report('FAULT a call is not taken off', fault(today, 'sort(i + 1, hi);\n    stack.pop();', 'sort(i + 1, hi);'));
