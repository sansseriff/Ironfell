// Every program of the ladder, run without a browser. Iron's by its own model runtime, SVG's against a stand-in for the page with a clock of its own.
import { compile, wire, type Setup } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { check } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live-check';
import { readFileSync } from 'node:fs';
const D = '/tmp/council59/scaling/ladder/';
const text = (f: string) => readFileSync(D + f, 'utf8');
const makeSteps = new Function(text('iron-proposed/steps.js') + 'return makeSteps;')();
export const load = (f: string): Setup => { const s = compile(text(f)); return f.startsWith('iron-proposed') ? (i, ui) => s(i, { ...ui, steps: makeSteps(ui) }) : s; };
export const picture = (m: any, at: number) => { m.set({ at }); const f: any = m.flush(); if (f.errors) throw new Error(f.errors.join('; ')); return new Map<string, any>([...m.records].map(([k, r]: any) => [k, r])); };
// Tokens as colours, so that they stand for themselves.
export const _ui = { tokens: [['grid', '#e2e8f0'], ['ink', '#0f172a'], ['ink-2', '#334155'], ['muted', '#94a3b8'], ['surface', '#ffffff'], ['series-1', '#0284c7'], ['series-2', '#ea580c'], ['series-3', '#16a34a'], ['series-4', '#7c3aed']].map(([k, v]) => [k, [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16) / 255).concat(1)]), size: [0, 0] };
export const open = (f: string) => { const m: any = wire(load(f), { at: 0, _ui } as any); const g: any = m.flush(); if (g.errors) throw new Error(f + ': ' + g.errors.join('; ')); return m; };
export const NAMES = ['1-linear', '2-quicksort', '3-heapsort', '4-dijkstra'];
if (import.meta.main) {
  for (const n of NAMES) {
    const b = open('iron-today/' + n + '.js'), c = open('iron-proposed/' + n + '.js'), last = b.outputs.last;
    let most = 0, where = '', differ = 0, n0 = 0; const by: Record<string, number> = {}, note = (k: string, l: string) => { const n = k.replace(/\d+$|[A-Z]+$/, '') + ' ' + l; by[n] = (by[n] ?? 0) + 1; };
    for (let at = 0; at <= last + 1e-9; at += 0.125) {
      const p = picture(b, at), q = picture(c, at); n0++;
      const clear = (r: any) => (r['appearance.opacity'] ?? 1) < 1e-6;
      for (const k of new Set([...p.keys(), ...q.keys()])) {
        const x = p.get(k), y = q.get(k);
        if (!x || !y) { if (!clear(x ?? y)) { note(k, 'there'); differ++; where ||= `${at}: ${k} only in ${x ? 'today' : 'proposed'}`; } continue; }
        if (clear(x) && clear(y)) continue;
        for (const l of Object.keys({ ...x, ...y })) { const v = x[l], w = y[l]; if (typeof v === 'number' && typeof w === 'number') { if (Math.abs(v - w) > 1e-6) { note(k, l); most = Math.max(most, Math.abs(v - w)); where ||= `${at}: ${k} ${l} ${v} ${w}`; differ++; } } else if (l !== 'id' && JSON.stringify(v) !== JSON.stringify(w) && !(l === 'appearance.opacity' && (v ?? 1) === (w ?? 1))) { note(k, l); differ++; where ||= `${at}: ${k} ${l} ${JSON.stringify(v)} ${JSON.stringify(w)}`; } }
      }
    }
    // Time of one frame's work in the program alone, in the middle of steps.
    const cost = (m: any) => { const t = performance.now(); for (let i = 0; i < 400; i++) { m.set({ at: (i * 0.037) % last }); m.flush(); } return ((performance.now() - t) / 400).toFixed(3); };
    console.log(n, 'steps', last + 1, 'positions', n0, 'differences between today and proposed:', differ, by, where, '| ms a frame', cost(b), cost(c), '| live-check today', check(load('iron-today/' + n + '.js'), { at: 1.3, _ui } as any).length, 'proposed', check(load('iron-proposed/' + n + '.js'), { at: 1.3, _ui } as any).length);
  }
  // The page's stand-in.
  let clock = 0; const due: any[] = [], timers: [number, () => void][] = [];
  class El { kids: El[] = []; a: Record<string, any> = {}; textContent = ''; parentNode: any = null; constructor(readonly tagName: string) {} get firstChild() { return this.kids[0]; } get lastChild() { return this.kids.at(-1); } setAttribute(k: string, v: any) { this.a[k] = v; } append(...es: El[]) { for (const e of es) { e.remove(); this.kids.push(e); e.parentNode = this; } } remove() { if (this.parentNode) this.parentNode.kids = this.parentNode.kids.filter((k: El) => k !== this); this.parentNode = null; } }
  const g = globalThis as any; const root = new El('svg'); g.document = { querySelector: () => root, createElementNS: (_: string, t: string) => new El(t) }; const real = performance.now.bind(performance); performance.now = () => clock; g.requestAnimationFrame = (f: any) => due.push(f); g.setTimeout = (f: any, ms: number) => timers.push([clock + ms, f]);
  for (const n of NAMES) { const { run } = await import(D + 'svg/' + n + '.js'); let out: any, over = false; run().then((r: any) => { out = r; over = true; }, (e: any) => { console.log(e); over = true; }); const t0 = clock; while (!over) { clock += 16.7; for (const f of due.splice(0)) f(clock); for (const t of timers.filter((t) => t[0] <= clock)) { timers.splice(timers.indexOf(t), 1); t[1](); } for (let i = 0; i < 30; i++) await null; if (clock - t0 > 6e5) { console.log('never ends'); break; } } console.log('svg', n, 'runs to its end in', ((clock - t0) / 1000).toFixed(1), 's, gives', JSON.stringify(out)); }
}
