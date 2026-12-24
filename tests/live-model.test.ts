// The signal API (OG-2): the hardest demo models written with it draw what their `run()` originals draw,
// record for record, through random inputs, strokes and clock ticks; and the mistakes the API invites are loud.
import { expect, test } from 'bun:test';
import { check } from '../src-ui/model/live-check';
import { LIVE_EXAMPLES } from '../src-ui/model/live-prompt';
import { compile, same, wire, type Setup } from '../src-ui/model/live';
import { normaliseScene, tokensOf, ui } from '../src-ui/model/scene';
import { LiveModels, type LiveAsk } from '../src-ui/runtime/live_models';
import { StrokeInputs } from '../src-ui/runtime/stroke_inputs';
import demo from '../src-ui/demo/demo.json';

type Inputs = Record<string, any>;
const facets = (demo as any).facets;
const text = (v: any): string | undefined => (typeof v === 'string' ? (v.length > 200 ? v : undefined) : v && typeof v === 'object' ? Object.values(v).map(text).find(Boolean) : undefined);
const tokens = [...new Set(JSON.stringify(facets.query).match(/list\('([a-z0-9-]+)', @/g)!.map((m) => m.slice(6, -4)))].map((k, i) => [k, [(i * 37 % 256) / 255, (i * 91 % 256) / 255, (i * 53 % 256) / 255, 1]]);
const _ui = { tokens, size: [0, 0] };
/** As `same`, but numbers may differ in the last places: a rewrite may add in another order. */
const near = (a: any, b: any): boolean => typeof a === 'number' && typeof b === 'number' ? Object.is(a, b) || Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a), Math.abs(b))
  : Array.isArray(a) && Array.isArray(b) ? a.length === b.length && a.every((x, i) => near(x, b[i]))
  : a && b && typeof a === 'object' && typeof b === 'object' ? Object.keys(a).length === Object.keys(b).length && Object.keys(a).every((k) => k in b && near(a[k], b[k]))
  : typeof a === 'string' && typeof b === 'string' && a !== b && /^M /.test(a) ? near(a.split(' ').map((x) => +x || x), b.split(' ').map((x) => +x || x)) : a === b;

/** A demo model as the worker runs it today. */
function original(id: string, size: number[] = [0, 0]) {
  let model: any;
  const run = new Function('defineModel', `${text(facets.query[id].source)!}\nreturn typeof run === 'function' ? run : null`)((m: any) => (model = m));
  model ??= { run };
  const state = typeof model.state === 'function' ? model.state() : structuredClone(model.state ?? {}), strokes = new StrokeInputs(), job = { node: id, source: '' };
  return {
    act: (name: string, args: any, inputs: Inputs) => strokes.apply(job, { args, preview: ['move', 'cancel'].includes(args.phase) }, model.actions[name](args, inputs, state)?.set) as Inputs | undefined,
    run(inputs: Inputs) {
      const all = { ...inputs, ...strokes.current(job) }, r = model.run(all, Object.assign(Object.create(ui), { size: { width: size[0], height: size[1] } }), state);
      const n = normaliseScene(r.scene, Object.keys(inputs), model.actions, tokensOf(tokens));
      return { items: new Map<string, any>([...n.scene, ...n.lines, ...n.rasters].map((x: any) => [x.id, x])), order: n.scene.map((x) => x.id), data: r.data ?? {} };
    },
  };
}

const plain = (v: any): any => JSON.parse(JSON.stringify(v, (_, x) => (ArrayBuffer.isView(x) ? Array.from(x as any) : x)) ?? 'null');
let seed = 1;
const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
const pick = <T,>(a: T[]) => a[Math.floor(random() * a.length)];

/** Both, side by side. `step` moves the inputs and may tick, `drags` are the strokes. */
function together(id: string, inputs: Inputs, steps: number, step: (i: Inputs) => Inputs, drags: [string, string][], { clock, size = [0, 0] }: { clock?: string; size?: number[] } = {}) {
  const old = original(id, size), source = compile(require('fs').readFileSync(`${import.meta.dir}/fixtures/live/${id.slice(1)}.js`, 'utf8'));
  const live = wire(source, { ...inputs, _ui: { tokens, size } });
  let now: Inputs = { ...inputs, ...(clock ? { [clock]: 0 } : {}) };
  // What a reader that takes only the changes sees.
  const seen = new Map<string, any>();
  let order: string[] = [];
  const compare = (what: string) => {
    const f = live.flush();
    if (f.errors) throw new Error(`${what}: ${f.errors[0]}`);
    for (const [k, c] of f.items) {
      if (!c) seen.delete(k);
      else if (!c.fields) seen.set(k, structuredClone(c.rec));
      else for (const x of c.fields) seen.get(k)[x] = structuredClone(c.rec[x]);
    }
    if (f.order) order = f.order;
    const o = old.run(now);
    for (const [k, r] of o.items) for (const x in r) if (!near(plain(r[x]), plain(seen.get(k)?.[x]))) throw new Error(`${what}: ${k}.${x} is ${JSON.stringify(plain(seen.get(k)?.[x]))?.slice(0, 120)}, was ${JSON.stringify(plain(r[x]))?.slice(0, 120)}`);
    expect([...seen.keys()].sort()).toEqual([...o.items.keys()].sort());
    expect(order.filter((k) => o.order.includes(k))).toEqual(o.order);
    for (const k in o.data) if (!near(plain(o.data[k]), plain(live.outputs[k]))) throw new Error(`${what}: output ${k} is ${JSON.stringify(live.outputs[k])?.slice(0, 120)}, was ${JSON.stringify(o.data[k])?.slice(0, 120)}`);
  };
  if (clock) live.tick(0); // the original steps once at the start
  compare('at first');
  for (let i = 0; i < steps; i++) {
    const r = random();
    if (drags.length && r < 0.4) {
      const [action, key] = pick(drags), at = [300 + random() * 900, 300 + random() * 500], points: number[][] = [];
      const go = (phase: string, p: number[][]) => {
        const c = p.at(-1)!, args = { key, phase, start: at, current: c, delta: [c[0] - at[0], c[1] - at[1]], points: p, shift: false };
        const a = old.act(action, args, now), b = live.act(action, args as any);
        expect(b).toEqual(a);
        now = { ...now, ...a };
        compare(`step ${i}, ${action} ${phase}`);
      };
      for (let k = 0; k < 3; k++) { points.push([at[0] + random() * 80 - 40, at[1] + random() * 80 - 40]); go('move', [points.at(-1)!]); }
      go(random() < 0.3 ? 'cancel' : 'end', points);
    } else {
      const change = step(now);
      now = { ...now, ...change };
      live.set(change);
      if (clock && now.running && r < 0.8) { now[clock]++; live.tick(1 / 60); }
      compare(`step ${i}, ${JSON.stringify(plain(change)).slice(0, 80)}`);
    }
  }
}

test('the Ising simulation: a buffer, a clock, a painted raster, a scan', () => {
  const step = (i: Inputs): Inputs => pick([{}, {}, { T: 1.5 + random() * 2 }, { h: random() - 0.5 }, { running: !i.running }]);
  together('#6I', { T: 2.2, h: 0, running: true }, 60, step, [['paint', 'lattice']], { clock: 't' });
});

test('the Ising page: its controls, readouts and plots, before a scan and during one', () => {
  const sim = (i: Inputs) => {
    const n = 2 + Math.floor(random() * 5), row = (k: number) => Array.from({ length: n }, () => random() * k), field = Math.abs(i.h) > 1e-9;
    return { now: i.T, scanning: false, m: random() * 2 - 1, e: -2 * random(), h: i.h, sweep: Math.floor(random() * 3000), xs: [1, 2, 3], ms: row(1), es: row(1).map((v) => 0.5 - 3 * v), Tc: 2.269,
      exactM: field ? null : pick([0, 0.8]), exactE: field ? null : -1.4, scan: pick([null, { Ts: row(4), C: row(4), chi: row(90), T: 2 }]) };
  };
  page({ T: 2.27, h: 0 }, () => pick([{ T: random() * 5 }, { h: random() * 2.4 - 1.2 }, { h: 0 }]), (i) => ({ sim: sim(i) }), 60, [['#6P', ['T', 'h', 'sim']], ['#6W', ['sim']], ['#8B', []]]);
});

const curves = (k: number) => [0, 1].map((m) => Array.from({ length: 12 }, (_, i) => [0.02 * k * (m + 1) * (4 + 3 * i), (900 * k) / (4 + 3 * i) / (m * 6 + 1), 4 + 3 * i]));
test('the trade-off plot: ranges that move, a drag along a curve', () => {
  const d = (k = 0.5 + random() * 2) => ({ d: { curves: curves(k), f: 1 + random() * 9, loss: 0.5 * k, heat: 40 / k } });
  together('#96', { ...d(1), L: 12, cable: 0 }, 60, () => pick([d(), { L: 4 + random() * 30 }, { cable: Math.floor(random() * 2) }]), [['slide', 'dot']]);
});

// The doublet's six, each fed what the ones above it give.
const lens = { z1: 30, R1: 50.3, t1: 6, R2: -53.3, gap: 1, R3: -51.4, t2: 3, R4: -230.8, back: 92.88, g1: 0, g2: 5, D: 16, field: 1.5 };
const bent = (i: Inputs): Inputs => pick([{ R1: 30 + random() * 60 }, { R3: -30 - random() * 60 }, { back: 60 + random() * 50 }, { gap: random() * 4 }, { D: 5 + random() * 20 }, { field: random() * 8 - 4 }, { g1: Math.floor(random() * 9) }, { z1: 5 + random() * 80 }]);
const above = (i: Inputs) => { const rx = original('#7c').run(i).data; return { rx, tr: original('#7j').run({ rx, D: i.D, field: i.field }).data }; };
test('the doublet: its prescription, with strokes along six handles', () => {
  together('#7c', lens, 60, bent, ['lens1', 'lens2', 'rim0', 'rim1', 'rim2', 'rim3'].map((k) => [k, k]));
});
test('the doublet: the trace and what is drawn from it', () => {
  for (const [id, names] of [['#7j', ['rx', 'D', 'field']], ['#7q', ['D', 'field', 'rx', 'tr']], ['#7x', ['rx', 'tr']], ['#84', ['rx', 'D']], ['#8J', ['rx', 'tr']]] as [string, string[]][]) {
    let all: Inputs = lens;
    const now = () => { const a: Inputs = { ...all, ...above(all) }; return Object.fromEntries(names.map((k) => [k, a[k]])); };
    together(id, now(), 25, () => { all = { ...all, ...bent(all) }; return now(); }, []);
  }
});

/** Each of a page's models beside its original, through `steps` random changes of the page's inputs. `above` is what the models give one another. */
function page(all: Inputs, move: (i: Inputs) => Inputs, above: (i: Inputs) => Inputs, steps: number, models: [string, string[], number[]?][]) {
  for (const [id, names, size] of models) {
    const now = () => { const a: Inputs = { ...all, ...above(all) }; return Object.fromEntries(names.map((k) => [k, a[k]])); };
    together(id, now(), steps, () => { all = { ...all, ...move(all) }; return now(); }, [], { size });
  }
}
test('the heatsink: ten models, two of them meshes', () => {
  const move = (): Inputs => pick([{ airflow: random() * 6 }, { airflow: random() * 6 }, { pins: 3 + random() * 10 }, { cut: random() * 64 - 32 }]);
  page({ airflow: 2, pins: 8, cut: 0 }, move, (i) => ({ th: original('#X').run(i).data }), 25, [
    ['#X', ['airflow', 'pins']], ['#z', [], [1600, 96]], ['#16', ['th', 'cut'], [948, 868]], ['#1E', ['airflow', 'pins', 'cut'], [568, 292]], ['#1L', ['th'], [568, 168]],
    ['#1S', ['th', 'airflow'], [568, 368]], ['#1Z', [], [900, 690]], ['#f', ['th', 'cut']], ['#AH', ['pins']], ['#AW', ['th']]]);
});

test('the beam: bent, coloured by its stress, with two plots on one axis', () => {
  page({ P: 5, a: 1.5 }, () => pick([{ P: random() * 11 }, { a: random() * 2.2 }]), (i) => ({ beam: original('#2J').run(i).data }), 40, [
    ['#2J', ['P', 'a']], ['#2c', ['P', 'a'], [560, 64]], ['#2q', ['beam'], [860, 92]], ['#2y', ['beam'], [0, 132]], ['#37', ['beam', 'a']], ['#2R', ['a', 'beam']]]);
});

test('the filter: a page, two handles with a held one, a design in steps', () => {
  const L = original('#3o').run({}).data, run = (id: string, i: Inputs) => original(id).run(i).data;
  page({ fc: 1000, Q: 0.707, L }, (i) => pick([{ fc: 10 ** (2 + random() * 2.3) }, { fc: i.fc * (1 + random() / 50) }, { Q: 0.5 + random() * 1.5 }, { Q: pick([0.5, 0.577, 0.707]) }]),
    (i) => { const ctl = { fc: i.fc, Q: i.Q, active: pick([null, 'fc']) }; return { ctl, d: run('#42', { ctl }) }; }, 40,
    [['#3o', []], ['#42', ['ctl']], ['#49', ['d', 'L']], ['#4G', ['d', 'L']], ['#4N', ['d', 'L']], ['#4U', ['d', 'L']]]);
  together('#3v', { fc: 1000, Q: 0.707, L }, 60, () => pick([{ fc: 10 ** (2 + random() * 2.3) }, { Q: 0.5 + random() * 1.5 }]), [['drag', 'fc-pill'], ['drag', 'fc-hit'], ['drag', 'q-chip']]);
});

test('the planner page: scrubbed numbers, labels, bands and a legend', () => {
  let simulate: any;
  new Function('defineModel', 'out', `${text(facets.query['#5b'].source)}\nout(simulate)`)(() => {}, (f: any) => (simulate = f));
  const step = (i: Inputs) => { const n = { peak: 2 + Math.round(random() * 60) / 10, cap: 5 + Math.round(random() * 30) / 2, ...pick([{ peak: i.peak }, { cap: i.cap }]) }; return { ...n, sim: simulate(n.peak, n.cap) }; };
  together('#5U', { peak: 5, cap: 10 }, 40, () => pick([{ peak: random() * 8 }, { cap: 5 + random() * 15 }]), []);
  together('#5b', { peak: 5, cap: 10, sim: simulate(5, 10) }, 60, step, [['scrub', 'peak-handle'], ['scrub', 'peak-pill'], ['scrub', 'cap-pill']]);
});

const draw = (setup: Setup, inputs: Inputs = { D: 3 }) => { const m = wire(setup, inputs), f = m.flush(); if (f.errors) throw new Error(f.errors[0]); return m; };

test('what a model cannot mean is said at once', () => {
  const dot = (o: any) => ({ key: 'a', cx: 0, cy: 0, r: 1, ...o });
  const wrong: [RegExp, Setup][] = [
    [/D is read while the model is set up.*x: \(\) => D\(\)/, ({ D }, ui) => ({ scene: [ui.circle(dot({ cx: D() }))] })],
    [/D is a signal: call it/, ({ D }, ui) => ({ scene: [ui.circle(dot({ cx: (D as any) * 2 }))] })],
    [/call it to get its value, D\(\)\.rays/, ({ D }, ui) => ({ scene: [ui.circle(dot({ cx: () => (D as any).rays }))] })],
    [/call it to get its value, \{ \.\.\.D\(\) \}/, ({ D }, ui) => ({ scene: [ui.circle({ ...dot({}), ...(D as any) })] })],
    [/call it to get its value, D\(\)\.length/, ({ D }) => ({ outputs: { n: () => D.length } })],
    [/change state with D\.set/, ({ D }) => { (D as any).x = 1; return {}; }],
    [/no input is named "gap" \(inputs: D\)/, ({ gap }, ui) => ({ scene: [ui.circle(dot({ cx: gap }))] })],
    [/a function as its key/, ({ D }, ui) => ({ scene: [ui.circle(dot({ key: () => 'a' + D() }))] })],
    [/has no key/, (_, ui) => ({ scene: [ui.circle({ cx: 0, cy: 0, r: 1 })] })],
    [/share the key "a"/, (_, ui) => ({ scene: [ui.circle(dot({})), ui.circle(dot({}))] })],
    [/share the key "x".*key \+ '-label'/, (_, ui) => ({ scene: ui.each(() => ['p', 'q'], (k: string) => k, () => ui.circle(dot({ key: 'x' }))) })],
    [/ui\.when\(\(\) => condition/, ({ D }, ui) => ({ scene: [() => D() > 1 && ui.circle(dot({}))] as any })],
    [/not while the picture is worked out/, (_, ui) => { const n = ui.state(0); return { scene: [ui.circle(dot({ cx: () => (n.set(n() + 1), n()) }))] }; }],
    [/reads itself/, (_, ui) => { const a: any = ui.derived(() => b()), b = ui.derived(() => a()); return { scene: [ui.circle(dot({ cx: a }))] }; }],
    [/returned "data"; it returns/, () => ({ data: {} }) as any],
    [/belongs at the top/, (_, ui) => ({ scene: ui.each(() => [1], String, () => { ui.state(0); return null; }) })],
    [/use ui\.buffer/, (_, ui) => { ui.state(new Float32Array(2)); return {}; }],
    [/ui\.each\(\(\) => list/, (_, ui) => ({ scene: ui.each([1], String, () => null) })],
    [/circle "a": cx: no lens/, (_, ui) => ({ scene: [ui.circle(dot({ cx: () => { throw new Error('no lens'); } }))] })],
  ];
  for (const [said, setup] of wrong) expect(() => draw(setup)).toThrow(said);
});

test('what stayed still is found by moving the model', () => {
  const at = (cx: unknown, more: any = {}) => ({ key: 'a', cx, cy: 0, r: 1, ...more });
  const frozen: [RegExp, Setup][] = [
    [/D went to 4, circle "a": x stayed at 3, and should be 4/, ({ D }, ui) => { const x = ui.untrack(() => D()); return { scene: [ui.circle(at(() => x))] }; }],
    [/output "n" stayed at 3, and should be 4/, ({ D }, ui) => { const n = ui.untrack(() => D()); return { outputs: { n: () => n } }; }],
    [/the action "add", circle "a": x stayed at 0/, (_, ui) => { const xs = ui.state({ list: [] as number[] }); return { actions: { add() { xs().list.push(1); } }, scene: [ui.circle(at(() => xs().list.length))] }; }],
    [/a ui\.tick, circle "a": x stayed at/, (_, ui) => { const b = ui.buffer(new Float32Array(1)); ui.tick(() => { b()[0]++; }); return { scene: [ui.circle(at(() => b()[0]))] }; }],
    [/cannot be checked: two set up from the same inputs differ/, (_, ui) => ({ scene: [ui.circle(at(() => Math.random()))] })],
  ];
  for (const [said, setup] of frozen) expect(check(setup, { D: 3 }).join('\n')).toMatch(said);
  const sound: Setup = ({ D, ov }, ui) => {
    const n = ui.state(1), cells = ui.buffer(new Float32Array(4)), from = ui.state(() => D() * 2);
    ui.tick((dt: number) => { cells.edit((c: Float32Array) => { c[0] += dt; }); from.update((v: number) => v + 1); });
    return {
      outputs: { sum: () => cells()[0] + n(), from },
      actions: { more() { n.update((v: number) => v + 1); }, slide({ phase, delta }: any) { return phase === 'move' || phase === 'end' ? { set: { D: 3 + delta[0] } } : undefined; } },
      scene: [
        ui.circle(at(() => ov().a?.x ?? D(), { drag: { axis: 'x', drives: ui.override('ov', 'a', 'x'), value: () => ov().a?.x ?? D() } })),
        ui.rect({ key: 'r', x: 0, y: 0, width: () => cells()[0], height: 2, drag: { action: 'slide' } }),
        ui.group({ x: D, opacity: () => 1 / D(), children: [ui.each(() => Array.from({ length: Math.max(0, Math.round(D())) }, (_, i) => ({ id: 'k' + ((i + n()) % 5), i })), (x: any) => x.id, (x: any, key: string, i: any) => [ui.text({ key, x: () => i() * 10, y: 0, content: () => x().id + x().i }), ui.when(() => i() > 1, () => ui.line({ key: key + '-l', x1: 0, y1: 0, x2: i, y2: 1 }))])] }),
      ],
    };
  };
  expect(check(sound, { D: 3, ov: {} })).toEqual([]);
});

test('a failure keeps the last picture, tells who failed, and mends whole', () => {
  const m = draw(({ D, x }, ui) => ({ scene: [
    ui.circle({ key: 'a', cx: () => { if (D() === 1) throw new Error('no'); return D(); }, cy: 0, r: 1 }), ui.circle({ key: 'b', cx: x, cy: 0, r: 1 })] }), { D: 3, x: 0 });
  m.set({ D: 1, x: 5 });
  expect(m.flush().errors).toEqual(['circle "a": cx: no']);
  m.set({ x: 6 });
  expect(m.flush().errors).toEqual(['circle "a": cx: no']);
  m.set({ D: 2 });
  const f = m.flush() as any;
  expect([...f.items].map(([k, c]: any) => [k, c.rec.x, [...c.fields]])).toEqual([['b', 6, ['x', 'bb']], ['a', 2, ['x', 'bb']]]);
});

test('only what a change reaches runs, and a key keeps its item', () => {
  let runs = 0;
  const m = draw(({ sel, list }, ui) => ({ scene: ui.each(list, (x: any) => x, (x: any, key: string) => ui.circle({ cx: () => (runs++, sel() === key ? 1 : 0), cy: 0, r: 1 })) }), { sel: 'a', list: ['a', 'b', 'c'] });
  runs = 0;
  m.set({ list: ['c', 'a', 'd'] });
  const f = m.flush() as any;
  expect(runs).toBe(1);
  expect([...f.items].map(([k, c]: any) => [k, c?.fields ?? !!c])).toEqual([['b', false], ['d', true]]);
  expect(f.order).toEqual(['c', 'a', 'd']);
  // A key that moves from one list to another in one step is one item that changed.
  const t = draw(({ left }, ui) => ({ scene: ['l', 'r'].map((side) => ui.each(() => ['p', 'q'].filter((k) => left().includes(k) === (side === 'l')), (k: string) => k, () => ui.circle({ cx: side === 'l' ? 0 : 9, cy: 0, r: 1 }))) }), { left: ['p'] });
  for (const left of [['q'], ['p', 'q'], [], ['p']]) { t.set({ left }); expect((t.flush() as any).errors).toBeNull(); expect(['p', 'q'].map((k) => t.records.get(k)!.x)).toEqual(['p', 'q'].map((k) => (left.includes(k) ? 0 : 9))); }
});

test('the converted models pass the check', () => {
  const read = (id: string) => compile(require('fs').readFileSync(`${import.meta.dir}/fixtures/live/${id}.js`, 'utf8'));
  expect(check(read('6I'), { T: 2.2, h: 0, running: true, _ui })).toEqual([]);
  expect(check(read('96'), { d: { curves: curves(1), f: 5, loss: 0.5, heat: 40 }, L: 12, cable: 0, _ui })).toEqual([]);
  expect(check(read('5b'), { peak: 5, cap: 10, sim: null, _ui })).toEqual([]);
  // The rest, each fed what the ones above it give.
  const out = (id: string, i: Inputs) => { const m = wire(read(id), { ...i, _ui }); m.flush(); return structuredClone(m.outputs); };
  const th = out('X', { airflow: 2, pins: 8 }), beam = out('2J', { P: 5, a: 1.5 }), L = out('3o', {}), d = out('42', { ctl: { fc: 1000, Q: 0.9, active: null } }), sim = out('6I', { T: 2.2, h: 0, running: true });
  const of: Record<string, Inputs> = { X: { airflow: 2, pins: 8 }, z: {}, 16: { th, cut: 0 }, '1E': { airflow: 2, pins: 8, cut: 0 }, '1L': { th }, '1S': { th, airflow: 2 }, '1Z': {}, f: { th, cut: 0 }, AH: { pins: 8 }, AW: { th },
    '2J': { P: 5, a: 1.5 }, '2c': { P: 5, a: 1.5 }, '2q': { beam }, '2y': { beam }, 37: { beam, a: 1.5 }, '2R': { beam, a: 1.5 },
    '3o': {}, '3v': { fc: 1000, Q: 0.9, L }, 42: { ctl: { fc: 1000, Q: 0.9, active: null } }, 49: { d, L }, '4G': { d, L }, '4N': { d, L }, '4U': { d, L }, '5U': { peak: 5, cap: 10 }, '6P': { T: 2.2, h: 0, sim }, '6W': { sim }, '8B': {} };
  for (const id in of) expect([id, check(read(id), { ...of[id], _ui: { tokens, size: [900, 700] } })]).toEqual([id, []]);
});

test('the examples in the instructions run, move and pass the check', () => {
  for (const { title, inputs, source } of LIVE_EXAMPLES) {
    expect([title, check(compile(source), { ...inputs, _ui })]).toEqual([title, []]);
    const m = wire(compile(source), { ...inputs, _ui });
    expect((m.flush() as any).items.size).toBeGreaterThan(3);
  }
  const dials = wire(compile(LIVE_EXAMPLES[2].source), { tilt: 0, roll: 0, _ui });
  dials.flush();
  const turn = (phase: any) => dials.act('turn', { key: 'tilt', current: [120, 200], phase });
  expect([turn('move'), (dials.flush() as any).outputs.sum]).toEqual([undefined, Math.PI / 2]);
  expect([turn('cancel'), (dials.flush() as any).outputs.sum]).toEqual([undefined, 0]);
  expect(turn('end')).toEqual({ tilt: Math.PI / 2 });
});

/** The demo's converted models wired as its document wires them, told what a person does there in any order: what stands is what models set up anew would draw. */
test('any history of a page leaves what a fresh one shows', () => {
  const read = (n: string) => require('fs').readFileSync(`${import.meta.dir}/fixtures/live/${n.slice(1)}.js`, 'utf8') as string;
  const ids = (require('fs').readdirSync(`${import.meta.dir}/fixtures/live`) as string[]).filter((f) => f.endsWith('.js') && !['6I.js', '6P.js', '6W.js', '96.js'].includes(f)).map((f) => '#' + f.slice(0, -3));
  const wiring = Object.fromEntries(ids.map((n) => {
    const bind: string = facets.query[n].input.bind.replace(/_ui: .*/, '');
    return [n, { links: [...bind.matchAll(/(\w+): get\((#\w+)\.query\.value, 'data'/g)].map(([, field, node]) => ({ field, node, path: [] })), lets: [...bind.matchAll(/(\w+): (#\w+)\.let\.value/g)].map(([, field, id]) => [field, id]) }];
  }));
  const values: Record<string, number> = Object.fromEntries(ids.flatMap((n) => wiring[n].lets.map(([, id]) => [id, facets.let[id].value])));
  const input = (n: string, only?: string[]) => Object.fromEntries(wiring[n].lets.filter(([, id]) => !only || only.includes(id)).map(([field, id]) => [field, values[id]]));
  let seq = 0;
  const all = (n: string): LiveAsk => ({ node: n, seq: ++seq, source: read(n), input: { ...input(n), _ui: { tokens, size: [900, 700] } }, links: wiring[n].links });
  // Upstream first, or last: a model set up before what it reads follows it once it comes.
  const run = (m: LiveModels, asks: LiveAsk[], rest: string[] = []) => m.run({ run: ++seq, asks, rest, owners: {} });
  const drawn = (m: LiveModels) => new Map([...(m as any).held].flatMap(([n, h]: any) => { expect([n, h.failed]).toEqual([n, undefined]); return [...h.model.records].map(([k, r]: any) => [`${n} ${k}`, plain(r)] as [string, any]); }));
  const page = new LiveModels(), awake = new Set(ids);
  run(page, ids.map(all).reverse());
  const strokes: [string, string, string][] = [['#5b', 'scrub', 'peak-handle'], ['#5b', 'scrub', 'cap-pill'], ['#3v', 'drag', 'fc-pill'], ['#3v', 'drag', 'q-chip'], ['#7c', 'lens1', 'lens1'], ['#7c', 'rim2', 'rim2']];
  const move = (changed: string[]) => {
    const asks = ids.filter((n) => awake.has(n) && wiring[n].lets.some(([, id]) => changed.includes(id))).map((n) => ({ node: n, seq: ++seq, input: input(n, changed) }));
    // Now and then what one drag moved comes in two answers.
    const cut = random() < 0.3 ? Math.floor(random() * asks.length) : asks.length;
    for (const part of [asks.slice(0, cut), asks.slice(cut)]) if (part.length) run(page, part);
  };
  for (let i = 0; i < 40; i++) {
    const r = random();
    if (r < 0.45) {
      const changed = [pick(Object.keys(values)), pick(Object.keys(values))];
      for (const id of changed) values[id] = facets.let[id].value * (0.8 + 0.4 * random()) + (facets.let[id].value ? 0 : random() * 4 - 2);
      move(changed);
    } else if (r < 0.8) {
      const [node, name, key] = pick(strokes), at = [600, 400];
      if (!awake.has(node)) continue;
      for (const phase of ['move', 'move', random() < 0.3 ? 'cancel' : 'end'] as const) {
        const by = [random() * 60 - 30, random() * 60 - 30];
        run(page, [{ node, seq: ++seq, input: {}, actions: [{ name, seq, args: { key, phase, start: at, current: [at[0] + by[0], at[1] + by[1]], delta: by, points: [], shift: false } as any }] }]);
        if (phase !== 'end') continue;
        const of = (page as any).held.get(node).model.now();
        const changed = wiring[node].lets.filter(([field, id]) => of[field] !== values[id]);
        for (const [field, id] of changed) values[id] = of[field];
        move(changed.map(([, id]) => id));
      }
    } else {
      // A page is left, and shown again.
      const n = pick(ids);
      if (awake.delete(n)) run(page, [], [n]);
      for (const n of ids) if (!awake.has(n) && random() < 0.6) { awake.add(n); run(page, [all(n)]); }
    }
    for (const n of ids) if (!awake.has(n) && ids.some((d) => wiring[d].links.some((l) => l.node === n))) { awake.add(n); run(page, [all(n)]); }
    if (i % 4) continue;
    const fresh = new LiveModels();
    run(fresh, ids.map(all));
    const now = drawn(page);
    for (const [k, r] of drawn(fresh)) if (awake.has(k.split(' ')[0]) && !same(now.get(k), r)) throw new Error(`step ${i}: ${k} is ${JSON.stringify(now.get(k))?.slice(0, 200)}, afresh ${JSON.stringify(r).slice(0, 200)}`);
  }
});
