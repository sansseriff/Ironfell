import { compile, wire } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live';
import { check } from '/Users/andrew/.t3/worktrees/iron/t3-5e00eb47-d8238be37cca058c/src-ui/model/live-check';
import { readFileSync } from 'node:fs';
const D = '/tmp/council59/scaling/ladder/', text = (f: string) => readFileSync(D + f, 'utf8'), helper = text('iron-proposed/steps.js');
const boot = (src: string, inputs: any, h = helper) => { const mk = new Function(h + 'return makeSteps;')(), s = compile(src), su: any = (i: any, ui: any) => s(i, { ...ui, steps: mk(ui) }); const m: any = wire(su, inputs); const f: any = m.flush(); if (f.errors) throw new Error(f.errors[0]); return { m, su }; };
// 1. The reader's own numbers: insertion sort whose array is an input.
const own = `defineModel(({ at, values }, ui) => {
  const run = ui.derived(() => { const A = values().map((v, id) => ({ id, v })), steps = [], say = (note) => steps.push(structuredClone({ note, A }));
    say('As given.'); for (let i = 1; i < A.length; i++) for (let j = i; j > 0 && A[j].v < A[j - 1].v; j--) { [A[j], A[j - 1]] = [A[j - 1], A[j]]; say(A[j - 1].v + ' goes before ' + A[j].v + '.'); } return steps; });
  const draw = (s) => [s.A.map((c, i) => ui.text({ key: 'v' + c.id, x: 60 + i * 62, y: 100, content: String(c.v) })), ui.text({ key: 'note', x: 60, y: 200, content: s.note })];
  return { outputs: { last: () => run().length - 1 }, scene: ui.steps(run, at, draw) };
});`;
{ const { m, su } = boot(own, { at: 0, values: [3, 1, 2] }); const show = () => [...m.records.values()].filter((r: any) => r.key !== 'note').sort((a: any, b: any) => a['transform2d.x'] - b['transform2d.x']).map((r: any) => r['text.content']).join(' ');
  const go = (c: any) => { m.set(c); const f: any = m.flush(); if (f.errors) throw new Error(f.errors[0]); }; go({ at: 99 }); console.log('reader numbers:', show()); go({ values: [9, 4, 7, 1, 5] }); console.log('changed:', show(), 'steps', m.outputs.last); console.log('live-check:', check(su, { at: 0.5, values: [3, 1, 2] })); }
// 2. The words of the next state from the moment it begins to move: one place.
{ const h = helper.replace('const out = { ...a };', 'const out = { ...b };').replace('if (a.pass && a.x', 'if (a.pass && a.x'); if (h === helper) throw 'no'; await Bun.write('/tmp/council59/scaling/measure/steps-next.js', h); }
// 3. As large as paths.js: 312 cells and 312 texts, 240 states, all of them recorded whole.
{ const big = `defineModel(({ at }, ui) => { const steps = Array.from({ length: 240 }, (_, k) => ({ done: Array.from({ length: 312 }, (_, i) => i * 7 % 312 < k) }));
  return { scene: ui.steps(steps, at, (s) => s.done.map((d, i) => [ui.rect({ key: 'c' + i, x: i % 26 * 30, y: (i / 26 | 0) * 30, width: 28, height: 28, fill: d ? '#7dd3fc' : '#f1f5f9' }), ui.text({ key: 't' + i, x: i % 26 * 30, y: (i / 26 | 0) * 30, content: String(i) })])) }; });`;
  const { m } = boot(big, { at: 0 }); const t: number[] = []; for (let i = 1; i < 600; i++) { const t0 = performance.now(); m.set({ at: i * 0.2 }); m.flush(); t.push(performance.now() - t0); } t.sort((a, b) => a - b); console.log('624 items: ms a frame, median', t[300].toFixed(2), '95%', t[570].toFixed(2), 'worst', t[598].toFixed(2)); }
