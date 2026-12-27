// The two sides of the live models (OG-3) without threads: what the runner tells, what the models answer, and what
// happens when one is slow, wrong, stuck or hidden. A run is held until the test lets it through.
import { expect, test } from 'bun:test';
import { pulse } from '../src-ui/model/live';
import { LiveModels, type LiveAsk, type LiveRun } from '../src-ui/runtime/live_models';
import { LiveRunner } from '../src-ui/runtime/live_runner';
import { Packer } from '../src-ui/runtime/pack';

const up = `defineModel(({ a }, ui) => ({ outputs: { twice: () => { if (a() < 0) throw new Error('below zero'); return 2 * a(); } }, scene: [ui.text({ key: 'a', x: 0, y: 0, content: () => 'a ' + a() })],
  actions: { set: ({ to }) => ({ set: { a: to } }) } }))`;
const down = `defineModel(({ two, b }, ui) => { const n = ui.state(0); return { outputs: { n: () => n() }, actions: { more() { n.update(x => x + 1); } },
  scene: [ui.text({ key: 'd', x: 0, y: 0, content: () => two() + ' ' + b() + ' ' + n() }), ui.text({ key: 'still', x: 0, y: 9, content: 'still' })] }; })`;
const link = [{ field: 'two', node: '#a', path: ['twice'] }];

/** Reads the packets as text: enough to say what is in one. */
const has = (packets: Uint8Array[], s: string) => packets.some((p) => Buffer.from(p).includes(s));

function world() {
  const runs: LiveRun[] = [];
  let models = new LiveModels(), clock = { owner: 0, turns: 0 }, replaced = 0, woken = 0;
  pulse.beat = (owner) => { clock = { owner, turns: clock.turns + 1 }; };
  const runner: LiveRunner = new LiveRunner((r) => runs.push(structuredClone(r)), () => clock, () => { replaced++; models = new LiveModels(); runs.length = 0; runner.restart(); }, () => woken++);
  const go = () => { const r = runs.shift()!; const bytes = models.run(r).slice(); pulse.beat(0); runner.answered(r.run, bytes); return r; };
  const all = () => { while (runs.length) go(); return runner.taken(); };
  return { runner, runs, go, all, ask: (...a: LiveAsk[]) => runner.ask(a, [], []), stuck: (owner: number) => { clock = { owner, turns: 99 }; }, counts: () => ({ replaced, woken }) };
}
const both = (seq = 1): LiveAsk[] => [{ node: '#d', seq: seq + 1, source: down, input: { two: 0, b: 1 }, links: link }, { node: '#a', seq, source: up, input: { a: 1 } }];

test('a chain answers in one run, whoever is asked first, and only what changed comes', () => {
  const w = world();
  w.ask(...both());
  expect(has(w.all(), '2 1 0')).toBe(true);
  w.ask({ node: '#a', seq: 3, input: { a: 5 } });
  const next = w.all();
  expect([has(next, 'a 5'), has(next, '10 1 0'), has(next, 'still')]).toEqual([true, true, false]);
  // Nothing changed: the ask is answered and no item comes.
  w.ask({ node: '#a', seq: 4, input: { a: 5 } });
  expect(w.all()[0].length).toBeLessThan(20);
});

test('outputs come when they are read, or once', () => {
  const w = world();
  w.ask(...both());
  expect(has(w.all(), 'twice')).toBe(false);
  w.ask({ node: '#a', seq: 3, input: {}, data: 'once' });
  expect(has(w.all(), 'twice')).toBe(true);
  w.ask({ node: '#a', seq: 4, input: { a: 2 } });
  expect(has(w.all(), 'twice')).toBe(false);
  w.ask({ node: '#a', seq: 5, input: {}, data: true });
  w.ask({ node: '#a', seq: 6, input: { a: 3 } });
  expect(has(w.all().slice(-1), 'twice')).toBe(true);
});

test('what is asked while a run is out goes in the next: the newest inputs, every action', () => {
  const w = world();
  w.ask(...both());
  w.ask({ node: '#a', seq: 3, input: { a: 7 } });
  for (const seq of [4, 5]) w.ask({ node: '#d', seq, input: {}, actions: [{ name: 'more', args: {}, seq }] });
  w.ask({ node: '#a', seq: 6, input: { a: 8 } });
  expect(w.runs.length).toBe(1);
  w.go();
  expect(w.runs[0].asks.map((a) => [a.node, a.seq, a.input, a.actions?.length])).toEqual([['#a', 6, { a: 8 }, 0], ['#d', 5, {}, 2]]);
  expect(has(w.all(), '16 1 2')).toBe(true);
});

test('a model that fails keeps its picture, says so once, and comes back; so does one that reads it', () => {
  const w = world();
  w.ask(...both());
  w.all();
  w.ask({ node: '#a', seq: 3, input: { a: -1 } });
  const bad = w.all();
  expect([has(bad, 'below zero'), has(bad, 'a -1')]).toEqual([true, true]);
  w.ask({ node: '#a', seq: 4, input: { a: -2 } });
  expect(has(w.all(), 'below zero')).toBe(false);
  w.ask({ node: '#a', seq: 5, input: { a: 4 } });
  expect(has(w.all(), '8 1 0')).toBe(true);
  // One that cannot be set up stops nobody else.
  w.ask({ node: '#x', seq: 6, source: 'defineModel(3)', input: {} }, { node: '#a', seq: 7, input: { a: 6 } });
  const mixed = w.all();
  expect([has(mixed, 'a model is defineModel'), has(mixed, 'a 6')]).toEqual([true, true]);
});

test('an action answers with what it sets, and its state survives hiding', () => {
  const w = world();
  w.ask(...both());
  w.ask({ node: '#a', seq: 3, input: {}, actions: [{ name: 'set', args: { to: 9 } as any, seq: 3 }] }, { node: '#d', seq: 4, input: {}, actions: [{ name: 'more', args: null, seq: 4 }] });
  const acted = w.all();
  expect([has(acted, '{"a":9}'), has(acted, '18 1 1')]).toEqual([true, true]);
  w.runner.ask([], ['#d'], []);
  w.ask({ node: '#a', seq: 5, input: { a: 1 } });
  expect(has(w.all(), '2 1 1')).toBe(false);
  w.ask({ ...both(6)[0] });
  expect(has(w.all(), '2 1 1')).toBe(true);
});

test('a clock: time comes with the ask, one step for all that passed, and the answer says whether it runs', () => {
  const w = world(), clock = `defineModel(({ on }, ui) => { const t = ui.state(0), n = ui.state(0); ui.tick(dt => { t.update(x => x + dt); n.update(x => x + 1); }, { while: on });
    return { outputs: { t }, scene: [ui.text({ key: 't', x: 0, y: 0, content: () => 'step ' + n() + ' at ' + t().toFixed(3) })] }; })`;
  // The flags of a packet with one model: after its name and number.
  const runs = (p: Uint8Array[]) => (p.at(-1)![1 + 8 + 2 + 4] & 128) > 0;
  w.ask({ node: '#c', seq: 1, source: clock, input: { on: false } });
  expect(runs(w.all())).toBe(false);
  w.ask({ node: '#c', seq: 2, input: { on: true } });
  expect(runs(w.all())).toBe(true);
  w.ask({ node: '#c', seq: 3, input: {}, dt: 0.02 });
  w.ask({ node: '#c', seq: 4, input: {}, dt: 0.02 });
  w.ask({ node: '#c', seq: 5, input: {}, dt: 0.03 });
  expect(has(w.all(), 'step 2 at 0.070')).toBe(true);
  // An hour away is one short step.
  w.ask({ node: '#c', seq: 6, input: {}, dt: 3600 });
  expect(has(w.all(), 'step 3 at 0.170')).toBe(true);
  // Told all again after a stop, it is not given that time twice.
  w.runner.restart();
  expect(has(w.all(), 'step 0 at 0.000') || has(w.all(), 'step 3')).toBe(false);
  w.ask({ node: '#c', seq: 12, input: { on: false } });
  expect(runs(w.all())).toBe(false);
});

test('a stuck model is stopped and named; the others are told everything again', async () => {
  const w = world();
  w.ask(...both());
  w.all();
  w.ask({ node: '#d', seq: 3, input: { b: 2 } });
  w.ask({ node: '#a', seq: 4, input: { a: 3 } });
  const before = w.counts();
  w.stuck((w.runner as any).owners['#d']);
  await new Promise((r) => setTimeout(r, 700));
  expect(w.counts()).toEqual({ replaced: before.replaced + 1, woken: before.woken + 1 });
  expect(w.runs[0].asks.map((a) => [a.node, a.seq, a.input, !!a.source])).toEqual([['#a', 4, { a: 3 }, true]]);
  const after = w.all();
  expect([has(after, 'ran longer than'), has(after, 'a 3')]).toEqual([true, true]);
  // A change sent before the engine knew says nothing now, and what comes with it is heard.
  w.ask({ node: '#d', seq: 5, input: { b: 3 } }, { node: '#a', seq: 6, input: { a: 4 } });
  const next = w.all();
  expect([has(next, '#d'), has(next, 'a 4')]).toEqual([false, true]);
  // Asked again, it is set up anew.
  w.ask({ ...both(5)[0] });
  expect(has(w.all(), '8 1 0')).toBe(true);
});

test('a long run of short functions is not stuck', async () => {
  const w = world();
  w.ask(...both());
  const busy = setInterval(() => pulse.beat(1), 20);
  await new Promise((r) => setTimeout(r, 700));
  clearInterval(busy);
  expect(w.counts().replaced).toBe(0);
  expect(has(w.all(), '2 1 0')).toBe(true);
});

test('a model nobody asked, whose size alone changes, says so, once', () => {
  const live = new LiveModels(), said: { node: string; size?: unknown }[] = [];
  (live as unknown as { pack: unknown }).pack = { start() {}, model(a: { node: string; size?: unknown }) { said.push({ node: a.node, size: a.size }); }, taken() { return null; } };
  const of = `defineModel(({ w }) => ({ outputs: { w: () => w(), other: 1 } }))`, box = `defineModel(({ d }, ui) => ({ size: () => [d().w, 20], scene: [ui.rect({ key: 'r', x: 0, y: 0, width: 5, height: 5 })] }))`;
  const input = { _ui: { tokens: [], size: [300, 200] } }, move = (run: number, w: number) => { said.length = 0; live.run({ run, asks: [{ node: '#a', seq: run, input: { w } }], rest: [], back: [] }); return said.filter((s) => s.node === '#b'); };
  live.run({ run: 1, asks: [{ node: '#a', seq: 1, source: of, input: { ...input, w: 10 } }, { node: '#b', seq: 1, source: box, input, links: [{ field: 'd', node: '#a', path: [] }] }], rest: [], back: [] });
  expect(said.find((s) => s.node === '#b')).toEqual({ node: '#b', size: { w: 10, h: 20 } });
  expect(move(2, 80)).toEqual([{ node: '#b', size: { w: 80, h: 20 } }]);
  expect(move(3, 80)).toEqual([]);
});

/** Models whose answers are kept as they were given to the packer. */
function answers() {
  const live = new LiveModels(), said: any[] = [];
  (live as unknown as { pack: unknown }).pack = { start() { said.length = 0; }, model(a: any) { said.push({ ...a, outputs: a.outputs && structuredClone(a.outputs), drawn: a.change && [...a.change.made, ...a.change.said.map((s: any) => s.it)].map((it: any) => it.values[0]), change: undefined }); }, taken() { return null; } };
  let run = 0;
  return (asks: Partial<LiveAsk>[], rest: string[] = []) => {
    live.run({ run: ++run, asks: asks.map((a) => ({ node: '#a', seq: run, input: {}, ...a })), rest, back: [] });
    return [...said];
  };
}
const bar = "scene: [ui.rect({ key: 'b', x: () => 1 / x(), y: 0, width: 5, height: 5 })]";

test('a picture that fails at first is all sent once it can be drawn', () => {
  const go = answers();
  expect(go([{ source: `defineModel(({ x }, ui) => ({ ${bar} }))`, input: { x: 0 } }])).toMatchObject([{ failed: expect.stringContaining('finite') }]);
  expect(go([{ input: { x: 2 } }])).toMatchObject([{ fresh: true, drawn: [0.5] }]);
  expect(go([{ input: { x: 4 } }])).toMatchObject([{ fresh: false, drawn: [0.25] }]);
});

test('an action that throws loses nothing else: not the picture, nor the actions after it', () => {
  const go = answers();
  go([{ source: `defineModel(({ x }, ui) => ({ ${bar}, actions: { bad() { throw new Error('oops'); }, good: () => ({ set: { x: 8 } }) } }))`, input: { x: 1 } }]);
  const said = go([{ input: { x: 2 }, actions: [{ name: 'bad', args: null, seq: 11 }, { name: 'good', args: null, seq: 12 }] }]);
  expect(said).toMatchObject([{ seq: 12, action: { name: 'good', set: { x: 8 } } }, { drawn: [0.125] }, { seq: 11, failed: 'Error: oops' }]);
});

test('a model that fails gives those that follow it what it last gave, and an edited buffer is heard', () => {
  const go = answers(), link = (path: string) => [{ field: 'y', node: '#a', path: [path] }];
  go([{ source: `defineModel(({ x }, ui) => { const all = ui.buffer(Float32Array.of(1)); return { outputs: { v: x, all }, ${bar}, actions: { more() { all.edit((v) => { v[0]++; }); } } }; })`, input: { x: 1 }, data: true },
    { node: '#b', source: 'defineModel(({ y }) => ({ outputs: { of: () => y() } }))', links: link('v'), data: true },
    { node: '#c', source: 'defineModel(({ y }) => ({ outputs: { of: () => y() } }))', links: [{ field: 'y', node: '#b', path: ['of'] }], data: true },
    { node: '#d', source: 'defineModel(({ y }) => ({ outputs: { of: () => y()[0] } }))', links: link('all'), data: true }]);
  const outs = (said: any[]) => Object.fromEntries(said.map((s) => [s.node, s.failed ? 'failed' : s.outputs?.of ?? s.outputs?.v]));
  expect(outs(go([{ input: { x: 0 } }]))).toEqual({ '#a': 'failed', '#b': 1, '#c': 1 });
  expect(outs(go([{ input: { x: 3 } }]))).toEqual({ '#a': 3, '#b': 3, '#c': 3 });
  expect(outs(go([{ actions: [{ name: 'more', args: null, seq: 20 }] }]))['#d']).toBe(2);
});

test('state that starts from an input starts again when that changed while the model rested', () => {
  const go = answers(), source = 'defineModel(({ x }, ui) => { const v = ui.state(() => x()), n = ui.buffer(new Float32Array(1)); return { outputs: { v, n: () => n()[0] }, actions: { more() { v.update((x) => x + 10); n.edit((n) => { n[0]++; }); } } }; })';
  const more = { actions: [{ name: 'more', args: null, seq: 9 }] };
  go([{ source, input: { x: 1 }, data: true }]);
  go([], ['#a']);
  expect(go([{ source, input: { x: 2 }, data: true }])).toMatchObject([{ outputs: { v: 2, n: 0 } }]);
  go([more]);
  go([], ['#a']);
  expect(go([{ source, input: { x: 2 }, data: true }])).toMatchObject([{ outputs: { v: 12, n: 1 } }]);
  go([], ['#a']);
  expect(go([{ source, input: { x: 3 }, data: true }])).toMatchObject([{ outputs: { v: 3, n: 1 } }]);
});

test('state keeps what was written of it while nobody reads it', () => {
  const go = answers();
  go([{ source: "defineModel(({ x, on }, ui) => { const v = ui.state(() => x()); return { actions: { more() { v.update((x) => x + 10); } }, scene: ui.when(on, () => ui.rect({ key: 'b', x: v, y: 0, width: 5, height: 5 })) }; })", input: { x: 1, on: true } }]);
  go([{ actions: [{ name: 'more', args: null, seq: 9 }] }]);
  go([{ input: { on: false } }]);
  expect(go([{ input: { on: true } }])).toMatchObject([{ drawn: [11] }]);
});

test('what is not data fails the model that says it, and no other', () => {
  const go = answers(), good = "defineModel((_, ui) => ({ outputs: { n: 1 } }))";
  const loop = 'const o = {}; o.o = o; return { outputs: { o: () => o } };';
  const said = go([{ node: '#x', source: 'defineModel(() => ({ outputs: { n: 10n } }))', data: true }, { source: good, data: true }, { node: '#y', source: `defineModel(() => { ${loop} })`, data: true },
    { node: '#z', source: "defineModel((_, ui) => ({ scene: [ui.rect({ key: 'r', x: 0, y: 0, width: 1, height: 1, meta: { n: 10n } })] }))" }]);
  const of = (n: string) => said.find((s) => s.node === n);
  for (const [n, why] of [['#x', 'output "n": a bigint is not data'], ['#y', 'holds itself'], ['#z', 'meta: a bigint']]) expect(of(n).failed).toContain(why);
  expect(of('#a')).toMatchObject({ outputs: { n: 1 } });
});

test('all that a model runs is its own, also what stands beside it and what its clock asks', () => {
  const go = answers(), seen: [string, number][] = [];
  let now = 0;
  pulse.beat = (owner) => { now = owner; };
  (globalThis as any).heard = (what: string) => { seen.push([what, now]); return true; };
  go([{ source: "heard('beside'); defineModel((_, ui) => { heard('setup'); ui.tick(() => heard('tick'), { while: () => heard('while') }); return { outputs: { n: () => heard('output') } }; })", owner: 5, data: true }]);
  go([{ dt: 0.02 }]);
  delete (globalThis as any).heard;
  expect(new Set(seen.map((s) => s[0]))).toEqual(new Set(['beside', 'setup', 'tick', 'while', 'output']));
  expect(seen.every((s) => s[1] === 5)).toBe(true);
});

test('names with a line break in them are not taken for others', () => {
  const pack = new Packer(), hex = (rows: object[]) => { pack.start(); pack.value(rows); return Buffer.from(pack.taken()).toString('latin1'); };
  expect(hex([{ 'a\nb': 1, c: 2 }, { a: 3, 'b\nc': 4 }])).toContain('b\nc');
});
