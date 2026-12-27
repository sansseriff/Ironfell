// The two sides of the programs' worker without threads: what a turn does (`live_models.ts`), and what the engine's
// side says when the worker is stuck or gone (`live_runner.ts`). Who has a turn, and when, is Rust's (`programs.rs`).
import { expect, test } from 'bun:test';
import { pulse } from '../src-ui/model/live';
import { Here, LiveModels, type Batch, type Turn } from '../src-ui/runtime/live_models';
import { LiveRunner } from '../src-ui/runtime/live_runner';
import { Packer, Said } from '../src-ui/runtime/pack';

/** Programs whose answers are kept as they were given to the packer. A turn is '#a''s and wants every output, if it does not say. */
function answers() {
  const live = new LiveModels(), said: any[] = [], pack = new Packer();
  const tell = (v: any) => (v instanceof Said ? (v.tag === 'failed' ? { failed: v.why } : v.tag) : v);
  (live as unknown as { pack: unknown }).pack = { start(n: number) { said.length = 0; pack.start(n); }, turn(a: any) { pack.turn(a); said.push({ ...a, outputs: a.outputs && Object.fromEntries(Object.entries(a.outputs).map(([k, v]) => [k, tell(v)])), drawn: a.change && [...a.change.made, ...a.change.said.map((s: any) => s.it)].map((it: any) => it.values[0]), change: undefined }); }, taken() { return null; } };
  let run = 0, owner = 0;
  const go = (...turns: Partial<Turn>[]) => {
    live.run({ run: ++run, gone: [], turns: turns.map((t) => ({ node: '#a', ...(t.source ? { owner: ++owner, wants: { '*': 2 } as const, fields: {} } : {}), ...t })) });
    return [...said];
  };
  return Object.assign(go, { live, gone: (...gone: string[]) => live.run({ run: ++run, gone, turns: [] }) });
}
const bar = "scene: [ui.rect({ key: 'b', x: () => 1 / x(), y: 0, width: 5, height: 5 })]";
const act = (...names: string[]) => ({ actions: names.map((name) => ({ name, args: null })) });
/** Reads another program's output `v`. */
const reader = "defineModel(({ y }) => ({ outputs: { of: () => y() } }))";

test('a program that reads another has what that gave, and only what changed is said', () => {
  const go = answers();
  go({ source: 'defineModel(({ x }) => ({ outputs: { v: () => 2 * x(), odd: () => x() % 2, no: () => { throw new Error("no") } } }))', fields: { x: 1 }, wants: { v: 1, odd: 1 } });
  expect(go({ node: '#b', source: reader, fields: { y: new Here('#a', 'v') } })).toMatchObject([{ fresh: true, outputs: { of: 2 } }]);
  // Asked only to say when one is another, it does not send it; and what nobody reads is not worked out.
  expect(go({ fields: { x: 3 } })).toMatchObject([{ fresh: false, outputs: { v: 'here' } }]);
  expect(go({ node: '#b', fields: { y: new Here('#a', 'v') } })).toMatchObject([{ outputs: { of: 6 } }]);
  expect(go({ fields: { x: 3 } })[0].outputs).toBeUndefined();
  // From then on it is to be sent: it is, though it did not change.
  expect(go({ wants: { v: 2, no: 2 } })).toMatchObject([{ outputs: { v: 6, no: { failed: 'no' } }, fresh: false }]);
  expect(go({ wants: { v: 2, no: 2 } })[0].outputs).toBeUndefined();
  // Each of them, for one that reads them all: those that are not known yet.
  expect(go({ wants: { '*': 2 }, fields: { x: 3 } })[0].outputs).toEqual({ odd: 1 });
});

test('what a program reads that is not there fails where it is read', () => {
  const go = answers();
  expect(go({ node: '#b', source: `defineModel(({ y, x }) => ({ outputs: { of: () => y(), x } }))`, fields: { x: 1, y: new Here('#a', 'v') } })).toMatchObject([{ outputs: { of: { failed: 'the model it reads, #a, has no answer' }, x: 1 } }]);
});

test('a model that says only that its size changed says so, once', () => {
  const go = answers(), size = (w: number) => go({ fields: { w } })[0].size;
  expect(go({ source: `defineModel(({ w }, ui) => ({ size: () => (w() ? [w(), 20] : undefined) }))`, fields: { w: 10 } })[0].size).toEqual({ w: 10, h: 20 });
  expect([size(80), size(0), size(0)]).toEqual([{ w: 80, h: 20 }, { w: 0, h: 0 }, undefined]);
});

test('a picture that fails at first is all sent once it can be drawn', () => {
  const go = answers();
  expect(go({ source: `defineModel(({ x }, ui) => ({ ${bar} }))`, fields: { x: 0 } })).toMatchObject([{ failed: expect.stringContaining('finite') }]);
  expect(go({ fields: { x: 2 } })).toMatchObject([{ fresh: true, drawn: [0.5] }]);
  expect(go({ fields: { x: 4 } })).toMatchObject([{ fresh: false, drawn: [0.25] }]);
});

test('actions are done until one sets something, which the document writes first; one that throws loses nothing else', () => {
  const go = answers();
  go({ source: `defineModel(({ x }, ui) => { const n = ui.state(0); return { ${bar}, outputs: { n }, actions: { bad() { n.set(9); throw new Error('oops'); }, more() { n.update((v) => v + 1); }, good: () => ({ set: { x: 8 } }) } }; })`, fields: { x: 1 } });
  const said = go({ fields: { x: 2 }, ...act('more', 'bad', 'good', 'more') });
  expect(said).toMatchObject([{ acted: 3, refused: undefined, action: { name: 'good', set: '{"x":8}' } }]);
  expect(said[0].drawn).toBeUndefined();
  // Its second half: what the document made of it. Till then its input was as before.
  expect(go({ fields: { x: 4 } })).toMatchObject([{ drawn: [0.25], outputs: { n: 1 } }]);
  expect(go(act('more'))).toMatchObject([{ acted: 1, outputs: { n: 2 } }]);
});

test('it is said whether a step of its clock failed or an action', () => {
  const go = answers(), oops = (what: string) => ({ acted: 1, refused: 'Error: ' + what, step: what === 'step' });
  go({ source: `defineModel(({ x }, ui) => { ui.tick(() => { throw new Error('step'); }, { while: () => x() === 1 }); return { ${bar}, actions: { mend: () => ({ set: { x: 2 } }), bad() { throw new Error('click'); } } }; })`, fields: { x: 1 } });
  expect(go({ dt: 0.1, ...act('mend') })).toMatchObject([{ ...oops('step'), action: { name: 'mend' } }]);
  expect(go({ dt: 0.1, ...act('bad') })).toMatchObject([oops('click')]);
  expect(go({ dt: 0.1, ...act('bad', 'mend') })).toMatchObject([{ ...oops('step'), acted: 2 }]);
});

test('an action whose write was refused did not happen', () => {
  const go = answers();
  go({ source: 'defineModel(({ x }, ui) => { const n = ui.state(0); return { outputs: { n, x }, actions: { more() { n.update((v) => v + 1); return { set: { x: 5 } }; } } }; })', fields: { x: 1 } });
  go(act('more'));
  expect(go({})[0].outputs).toEqual({ n: 1 });
  go(act('more'));
  expect(go({ undo: 2 })[0].outputs).toBeUndefined();
  expect(go({ fields: { x: 2 } })[0].outputs).toEqual({ x: 2 });
});

test('a stroke\'s moves show what they set, in their own program, until its end', () => {
  const go = answers(), drag = (phase: 'move' | 'end' | 'cancel', to: number) => ({ actions: [{ name: 'to', args: { phase, to } as any }] });
  go({ source: 'defineModel(({ x }) => ({ outputs: { x }, actions: { to: ({ to }) => ({ set: { x: to } }) } }))', fields: { x: 1 } });
  expect(go({ actions: [...drag('move', 3).actions, ...drag('move', 4).actions] })).toMatchObject([{ acted: 2, outputs: { x: 4 } }]);
  expect(go(drag('cancel', 4))[0].outputs).toEqual({ x: 1 });
  go(drag('move', 6));
  expect(go(drag('end', 7))).toMatchObject([{ action: { set: '{"x":7}' } }]);
  // A limit made it 5.
  expect(go({ fields: { x: 5 } })[0].outputs).toEqual({ x: 5 });
});

test('a clock: one step for all the time that passed, and it says whether it runs', () => {
  const go = answers();
  const clock = `defineModel(({ on }, ui) => { const t = ui.state(0), n = ui.state(0); ui.tick(dt => { if (n() === 4) throw new Error('no'); t.update(x => x + dt); n.update(x => x + 1); }, { while: on }); return { outputs: { t: () => +t().toFixed(3), n } }; })`;
  expect(go({ source: clock, fields: { on: false } })[0].runs).toBe(false);
  expect(go({ fields: { on: true } })[0].runs).toBe(true);
  expect(go({ dt: 0.07 })[0]).toMatchObject({ runs: true, outputs: { t: 0.07, n: 1 } });
  // An hour away is one short step.
  expect(go({ dt: 3600 })[0].outputs).toEqual({ t: 0.17, n: 2 });
  go({ dt: 0.01 }); go({ dt: 0.01 });
  // A step that throws did not happen, though the rest did, and the clock stands until something changes.
  expect(go({ dt: 0.01 })[0]).toMatchObject({ refused: 'Error: no', runs: false, outputs: undefined });
  expect(go({ fields: { on: true } })[0].runs).toBe(true);
});

test('a model that fails leaves those that read it with what it last gave, and an edited buffer is heard', () => {
  const go = answers();
  go({ source: `defineModel(({ x }, ui) => { const all = ui.buffer(Float32Array.of(1)); return { outputs: { v: x, all }, ${bar}, actions: { more() { all.edit((v) => { v[0]++; }); } } }; })`, fields: { x: 1 } });
  go({ node: '#b', source: reader, fields: { y: new Here('#a', 'v') } });
  const all = go({ node: '#c', source: reader, fields: { y: new Here('#a', 'all') } })[0].outputs.of;
  expect(go({ fields: { x: 0 } })).toMatchObject([{ failed: expect.stringContaining('finite'), outputs: undefined }]);
  expect(go({ node: '#b', fields: { y: new Here('#a', 'v') } })[0].outputs).toBeUndefined();
  go({ fields: { x: 3 } });
  expect(go({ node: '#b', fields: { y: new Here('#a', 'v') } })[0].outputs).toEqual({ of: 3 });
  go(act('more'));
  expect(go({ node: '#c', fields: { y: new Here('#a', 'all') } })[0].outputs).toEqual({ of: Float32Array.of(2) });
  expect(all).toEqual(Float32Array.of(1));
});

test('state keeps what was written of it while nobody reads it, and starts again when what it began from changed', () => {
  const go = answers();
  go({ source: "defineModel(({ x, on }, ui) => { const v = ui.state(() => x()); return { actions: { more() { v.update((x) => x + 10); } }, scene: ui.when(on, () => ui.rect({ key: 'b', x: v, y: 0, width: 5, height: 5 })) }; })", fields: { x: 1, on: true } });
  go(act('more'));
  go({ fields: { on: false } });
  expect(go({ fields: { on: true } })).toMatchObject([{ drawn: [11] }]);
  // Also if it begins the same.
  const put = answers();
  put({ source: 'defineModel(({ x, z }, ui) => { const s = ui.state(() => { x(); return [0]; }); return { outputs: { s, z }, actions: { put() { s.set([5]); } } }; })', fields: { x: 1, z: 0 } });
  put(act('put'));
  expect(put({ fields: { z: 1 } })[0].outputs).toEqual({ z: 1 });
  expect(put({ fields: { x: 2 } })[0].outputs).toEqual({ s: [0] });
});

test('one made anew begins again, and what it gave stands until it gives something', () => {
  const go = answers(), source = (v: string) => `defineModel(({ x }, ui) => ({ outputs: { v: () => ${v} }, ${bar} }))`;
  go({ source: source('x()'), fields: { x: 2 } });
  go({ node: '#b', source: reader, fields: { y: new Here('#a', 'v') } });
  expect(go({ source: source('10 * x()'), fields: { x: 0 } })[0].failed).toContain('finite');
  expect(Object.entries(go({ node: '#b', fields: { y: new Here('#a', 'v') } })[0]).filter(([k, v]) => ['outputs', 'failed'].includes(k) && v !== undefined)).toEqual([]);
  expect(go({ fields: { x: 1 } })[0]).toMatchObject({ fresh: true, outputs: { v: 10 } });
  expect(go({ node: '#b', fields: { y: new Here('#a', 'v') } })[0].outputs).toEqual({ of: 10 });
  go.gone('#a');
  expect(go({ node: '#b', fields: { y: new Here('#a', 'v') } })[0].outputs).toMatchObject({ of: { failed: expect.stringContaining('#a') } });
});

test('what is not data fails the output that says it, or the program that draws it, and no other', () => {
  const go = answers(), loop = 'const o = {}; o.o = o; return { outputs: { o: () => o, ok: 1 } };';
  const said = go({ node: '#x', source: 'defineModel(() => ({ outputs: { n: 10n, ok: 1 } }))' }, { source: 'defineModel(() => ({ outputs: { n: 1 } }))' }, { node: '#y', source: `defineModel(() => { ${loop} })` },
    { node: '#z', source: "defineModel((_, ui) => ({ scene: [ui.rect({ key: 'r', x: 0, y: 0, width: 1, height: 1, meta: { n: 10n } })] }))" }, { node: '#w', source: "defineModel((_, ui) => ({ scene: [ui.rect({ key: 'r', name: 10n, x: 0, y: 0, width: 1, height: 1 })] }))" });
  const of = (n: string) => said.find((s) => s.node === n);
  expect([of('#x').outputs, of('#y').outputs]).toMatchObject([{ n: { failed: expect.stringContaining('a bigint is not data') }, ok: 1 }, { o: { failed: expect.stringContaining('holds itself') }, ok: 1 }]);
  expect([of('#z').failed, of('#w').failed]).toEqual([expect.stringContaining('meta: a bigint'), expect.stringContaining('name: a bigint')]);
  expect(of('#a')).toMatchObject({ outputs: { n: 1 } });
  // Nor does an action whose write is none; and an output that is nothing now is gone.
  go({ source: 'defineModel(({ x }) => ({ outputs: { v: () => (x() ? 10 : undefined) }, actions: { bad: () => ({ set: { x: 10n } }) } }))', fields: { x: 1 } });
  expect(go(act('bad'))).toMatchObject([{ acted: 1, refused: expect.stringContaining('bigint') }]);
  expect(go({ fields: { x: 0 } })[0].outputs).toEqual({ v: undefined });
});

test('all that a program runs is its own, also what stands beside it and what its clock asks', () => {
  const go = answers(), seen: [string, number][] = [];
  let now = 0;
  pulse.beat = (owner) => { now = owner; };
  (globalThis as any).heard = (what: string) => { seen.push([what, now]); return true; };
  go({ source: "heard('beside'); defineModel((_, ui) => { heard('setup'); ui.tick(() => heard('tick'), { while: () => heard('while') }); return { outputs: { n: () => heard('output') } }; })", owner: 5 });
  go({ dt: 0.02 });
  delete (globalThis as any).heard;
  expect(new Set(seen.map((s) => s[0]))).toEqual(new Set(['beside', 'setup', 'tick', 'while', 'output']));
  expect(seen.every((s) => s[1] === 5)).toBe(true);
});

test('one that draws what cannot be sent, or whose state cannot begin, fails alone and can come back', () => {
  const go = answers();
  const path = { node: '#x', source: "defineModel(({ y }, ui) => ({ scene: [ui.rect({ key: 'first', x: 0, y: 0, width: 5, height: 5 }), ui.path({ key: 'p', xy: () => y() ? new Float32Array([0, 0, 1, 1]) : new BigInt64Array(4) })] }))" };
  const state = { node: '#y', source: "defineModel(({ y }, ui) => { const s = ui.state(() => { if (!y()) throw new Error('no'); return 1; }); return { outputs: { s }, actions: { put() { s.set(9); } } }; })" };
  const said = go({ ...path, fields: { y: 0 } }, { source: 'defineModel(({ x }) => ({ outputs: { x } }))', fields: { x: 1 } }, { ...state, fields: { y: 1 } });
  // Lost with what it could not send, it is to be made anew.
  expect(said).toMatchObject([{ fresh: true, failed: expect.stringContaining('unsupported view') }, { outputs: { x: 1 } }, { outputs: { s: 1 } }]);
  expect(go({ ...path, fields: { y: 1 } })[0]).toMatchObject({ fresh: true, drawn: [expect.anything(), expect.anything()] });
  expect(go({ node: '#y', fields: { y: 0 } })[0].outputs).toEqual({ s: { failed: 'no' } });
  expect(go({ node: '#y', fields: { y: 2 } })[0].outputs).toEqual({ s: 1 });
  expect(go({ node: '#w', source: 'defineModel(3)' })[0]).toMatchObject({ fresh: true, failed: expect.stringContaining('a model is defineModel') });
});

test('no two shapes of a record are taken for each other', () => {
  const pack = new Packer(), rows = [{ [JSON.stringify(['a', 'b\nc'])]: 7 }, { 'a\nb': 1, c: 2 }, { a: 3, 'b\nc': 4 }];
  pack.start(1);
  pack.value(rows);
  expect((pack as any).shaped).toBe(3);
});

/** The engine's side, with a worker that is looked at and never there. */
function runner() {
  const posted: Uint8Array[] = [];
  let clock = { owner: 0, turns: 0 }, replaced = 0, woken = 0;
  const r = new LiveRunner((b) => posted.push(b), () => clock, () => replaced++, () => woken++);
  return { r, posted, at: (owner: number, turns: number) => { clock = { owner, turns }; }, beat: () => { clock = { owner: 3, turns: clock.turns + 1 }; }, counts: () => ({ replaced, woken }) };
}
const batch = (run: number) => new Uint8Array(new Uint32Array([run, 0, 0]).buffer);
/** A packet that says the worker is lost: whose function ran, and why. */
const lost = (p: Uint8Array) => { const v = new DataView(p.buffer, p.byteOffset); return [p[0], v.getUint32(5, true), new TextDecoder().decode(p.subarray(17))]; };

test('a function that never ends is stopped, and the document is told whose it was', async () => {
  const { r, at, counts } = runner();
  r.give(batch(1));
  at(3, 9);
  await new Promise((done) => setTimeout(done, 700));
  expect(counts()).toEqual({ replaced: 1, woken: 1 });
  expect([r.busy(), r.taken().map(lost)]).toEqual([false, [[1, 3, expect.stringContaining('ran longer than 250 ms')]]]);
  // What the last worker still says is nothing.
  r.answered(1, new Uint8Array(1));
  expect(r.taken()).toEqual([]);
});

test('a long run of short functions is not stuck', async () => {
  const { r, beat, counts } = runner();
  r.give(batch(1));
  const busy = setInterval(beat, 20);
  await new Promise((done) => setTimeout(done, 700));
  clearInterval(busy);
  expect([counts().replaced, r.busy()]).toEqual([0, true]);
  r.answered(1, Uint8Array.of(0));
  expect([r.taken().length, r.busy()]).toEqual([1, false]);
});

test('a worker that goes between batches is said to be lost too', () => {
  const { r } = runner();
  r.crashed('gone');
  expect(r.taken().map(lost)).toEqual([[1, 0, "the code model's sandbox failed: gone"]]);
});
