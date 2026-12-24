// The signal API (OG-2): the hardest demo models written with it draw what their `run()` originals draw,
// record for record, through random inputs, strokes and clock ticks; and the mistakes the API invites are loud.
import { expect, test } from 'bun:test';
import { check } from '../src-ui/model/live-check';
import { LIVE_EXAMPLES } from '../src-ui/model/live-prompt';
import { compile, same, wire, type Setup } from '../src-ui/model/live';
import { normaliseScene, tokensOf, ui } from '../src-ui/model/scene';
import { StrokeInputs } from '../src-ui/runtime/stroke_inputs';
import demo from '../src-ui/demo/demo.json';

type Inputs = Record<string, any>;
const facets = (demo as any).facets;
const text = (v: any): string | undefined => (typeof v === 'string' ? (v.length > 200 ? v : undefined) : v && typeof v === 'object' ? Object.values(v).map(text).find(Boolean) : undefined);
const tokens = [...new Set(JSON.stringify(facets.query).match(/list\('([a-z0-9-]+)', @/g)!.map((m) => m.slice(6, -4)))].map((k, i) => [k, [(i * 37 % 256) / 255, (i * 91 % 256) / 255, (i * 53 % 256) / 255, 1]]);
const _ui = { tokens, size: [0, 0] };

/** A demo model as the worker runs it today. */
function original(id: string) {
  let model: any;
  const run = new Function('defineModel', `${text(facets.query[id].source)!}\nreturn typeof run === 'function' ? run : null`)((m: any) => (model = m));
  model ??= { run };
  const state = typeof model.state === 'function' ? model.state() : structuredClone(model.state ?? {}), strokes = new StrokeInputs(), job = { node: id, source: '' };
  return {
    act: (name: string, args: any, inputs: Inputs) => strokes.apply(job, { args, preview: ['move', 'cancel'].includes(args.phase) }, model.actions[name](args, inputs, state)?.set) as Inputs | undefined,
    run(inputs: Inputs) {
      const all = { ...inputs, ...strokes.current(job) }, r = model.run(all, Object.assign(Object.create(ui), { size: { width: 0, height: 0 } }), state);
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
function together(id: string, inputs: Inputs, steps: number, step: (i: Inputs) => Inputs, drags: [string, string][], clock?: string) {
  const old = original(id), source = compile(require('fs').readFileSync(`${import.meta.dir}/fixtures/live/${id.slice(1)}.js`, 'utf8'));
  const live = wire(source, { ...inputs, _ui });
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
    for (const [k, r] of o.items) for (const x in r) if (!same(plain(r[x]), plain(seen.get(k)?.[x]))) throw new Error(`${what}: ${k}.${x} is ${JSON.stringify(plain(seen.get(k)?.[x]))?.slice(0, 120)}, was ${JSON.stringify(plain(r[x]))?.slice(0, 120)}`);
    expect([...seen.keys()].sort()).toEqual([...o.items.keys()].sort());
    expect(order.filter((k) => o.order.includes(k))).toEqual(o.order);
    for (const k in o.data) if (!same(plain(o.data[k]), plain(live.outputs[k]))) throw new Error(`${what}: output ${k} is ${JSON.stringify(live.outputs[k])?.slice(0, 120)}, was ${JSON.stringify(o.data[k])?.slice(0, 120)}`);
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
  together('#6I', { T: 2.2, h: 0, running: true }, 60, step, [['paint', 'lattice']], 't');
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

test('the planner page: scrubbed numbers, labels, bands and a legend', () => {
  let simulate: any;
  new Function('defineModel', 'out', `${text(facets.query['#5b'].source)}\nout(simulate)`)(() => {}, (f: any) => (simulate = f));
  const step = (i: Inputs) => { const n = { peak: 2 + Math.round(random() * 60) / 10, cap: 5 + Math.round(random() * 30) / 2, ...pick([{ peak: i.peak }, { cap: i.cap }]) }; return { ...n, sim: simulate(n.peak, n.cap) }; };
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
