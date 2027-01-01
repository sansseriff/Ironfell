// The signal API (plans/specs/one-graph.md §3.1): the demo's models draw after any history what they would draw
// set up afresh, and the mistakes the API invites are loud.
import { expect, test } from 'bun:test';
import { check, others } from '../src-ui/model/live-check';
import { LEAVES } from '../src-ui/model/drawn';
import { LIVE_EXAMPLES } from '../src-ui/model/live-prompt';
import { ABOUT, compile, same, wire, type Change, type Setup } from '../src-ui/model/live';
import { LiveModels, type Turn } from '../src-ui/runtime/live_models';
import { unpack } from '../src-ui/runtime/unpack';
import demo from '../src-ui/demo/demo.json';

type Inputs = Record<string, any>;
const facets = (demo as any).facets;
const named = (name: string) => Object.keys(facets.query).find((id) => facets.name[id]?.text === name)!.slice(1);
/** The library's modules, by name: they give, and draw nothing. */
const modules = Object.fromEntries(Object.entries(facets.query as Record<string, any>).filter(([, q]) => /^export /m.test(q.source ?? '')).map(([id, q]) => [facets.name[id].text, q.source]));
const imports = JSON.stringify({ ...modules, 'std:motion': await Bun.file('core/iron_document/src/std/motion.module.js').text() });
const read = (id: string): string => { const { source } = facets.query[id]; return /^import /m.test(source) ? `//@imports ${imports}\n${source}` : source; };
const tokens = [...new Set(JSON.stringify(facets.query).match(/list\('([a-z0-9-]+)', @/g)!.map((m) => m.slice(6, -4))).add('curve')].map((k, i) => [k, [(i * 37 % 256) / 255, (i * 91 % 256) / 255, (i * 53 % 256) / 255, 1]]);
const _ui = { tokens, size: [0, 0] };
const plain = (v: any): any => JSON.parse(JSON.stringify(v, (_, x) => (ArrayBuffer.isView(x) ? Array.from(x as any) : x)) ?? 'null');
let seed = 1;
const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
const pick = <T,>(a: T[]) => a[Math.floor(random() * a.length)];

const curves = (k: number) => [0, 1].map((m) => Array.from({ length: 12 }, (_, i) => [0.02 * k * (m + 1) * (4 + 3 * i), (900 * k) / (4 + 3 * i) / (m * 6 + 1), 4 + 3 * i]));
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

/** What a reader that takes only the changes holds, beside the model's own records. */
function followed(setup: Setup, inputs: Inputs) {
  const m = wire(setup, inputs), seen = new Map<number, any>();
  let order: number[] = [];
  return (change?: Inputs) => {
    if (change) m.set(change);
    const f = m.flush();
    if (f.errors) return;
    for (const n of f.gone) if (!seen.delete(n)) throw new Error(`${n} went and never was`);
    for (const it of f.made) seen.set(it.n, { leaves: LEAVES[it.kind.type], values: [...it.values], about: it.about });
    for (const { it, mask } of f.said) { const s = seen.get(it.n); s.leaves.forEach((_: string, i: number) => { if (mask & (1 << i)) s.values[i] = it.values[i]; }); if (mask & ABOUT) s.about = it.about; }
    if (f.order) order.splice(f.order.at, f.order.gone, ...f.order.came);
    const held = order.map((n) => { const s = seen.get(n); return [s.about.id, { ...s.about, ...Object.fromEntries(s.leaves.map((l: string, i: number) => [l, s.values[i]]).filter(([, v]: any) => v !== undefined)) }] as [string, any]; });
    if (seen.size !== order.length || !same(held.map((h) => h[0]), m.order())) throw new Error('other items, or another order');
    const right = m.records;
    for (const [id, r] of held) if (!same(right.get(id), r)) throw new Error(`${id} after ${JSON.stringify(change)?.slice(0, 80)}: ${JSON.stringify(r)?.slice(0, 160)}, not ${JSON.stringify(right.get(id)).slice(0, 160)}`);
  };
}
/** Which leaves of which shapes a flush says. */
const words = (f: Change) => f.said.map(({ it, mask }) => [it.id, LEAVES[it.kind.type].filter((_, i) => mask & (1 << i))]);
test('the changes alone say what the picture is, also of what an item no longer has', () => {
  const go = followed(({ n }, ui) => ({ scene: [ui.points({ key: 'p', xy: () => new Float32Array(2 * n()) }), ui.circle({ key: 'c', cx: 0, cy: 0, r: 1, meta: () => (n() ? { n: n() } : undefined) })] }), { n: 3, _ui });
  for (const n of [undefined, 0, 2, 0, 5]) go(n === undefined ? undefined : { n });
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
  expect(words(f)).toEqual([['b', ['transform2d.x']], ['a', ['transform2d.x']]]);
  expect(f.said.map(({ it }: any) => it.values[0])).toEqual([6, 2]);
});

test('only what a change reaches runs, and a key keeps its item', () => {
  let runs = 0;
  const m = draw(({ sel, list }, ui) => ({ scene: ui.each(list, (x: any) => x, (x: any, key: string) => ui.circle({ cx: () => (runs++, sel() === key ? 1 : 0), cy: 0, r: 1 })) }), { sel: 'a', list: ['a', 'b', 'c'] });
  runs = 0;
  m.set({ list: ['c', 'a', 'd'] });
  const f = m.flush() as any;
  expect(runs).toBe(1);
  expect([f.gone, f.made.map((it: any) => it.id), words(f), f.order]).toEqual([[1], ['d'], [], { at: 0, gone: 3, came: [2, 0, 3] }]);
  expect(m.order()).toEqual(['c', 'a', 'd']);
  // A key that moves from one list to another in one step is one item that changed.
  const t = draw(({ left }, ui) => ({ scene: ['l', 'r'].map((side) => ui.each(() => ['p', 'q'].filter((k) => left().includes(k) === (side === 'l')), (k: string) => k, () => ui.circle({ cx: side === 'l' ? 0 : 9, cy: 0, r: 1 }))) }), { left: ['p'] });
  for (const left of [['q'], ['p', 'q'], [], ['p']]) { t.set({ left }); expect((t.flush() as any).errors).toBeNull(); expect(['p', 'q'].map((k) => t.records.get(k)!['transform2d.x'])).toEqual(['p', 'q'].map((k) => (left.includes(k) ? 0 : 9))); }
});

test('the demo\'s models pass the check', () => {
  const model = (id: string) => compile(read('#' + id));
  expect(check(model('6I'), { T: 2.2, h: 0, running: true, _ui })).toEqual([]);
  expect(check(model('96'), { d: { curves: curves(1), f: 5, loss: 0.5, heat: 40 }, L: 12, cable: 0, _ui })).toEqual([]);
  expect(check(model('5b'), { peak: 5, cap: 10, sim: null, _ui })).toEqual([]);
  // The rest, each fed what the ones above it give.
  const out = (id: string, i: Inputs) => { const m = wire(model(id), { ...i, _ui }); m.flush(); return structuredClone(m.outputs); };
  const th = out('X', { airflow: 2, pins: 8 }), beam = out('2J', { P: 5, a: 1.5 }), L = out('3o', {}), d = out('42', { ctl: { fc: 1000, Q: 0.9, active: null } }), sim = out('6I', { T: 2.2, h: 0, running: true });
  const lens = { z1: 30, R1: 50.3, t1: 6, R2: -53.3, gap: 1, R3: -51.4, t2: 3, R4: -230.8, back: 92.88, g1: 0, g2: 5, D: 16, field: 1.5 }, rx = out('7c', lens), tr = out('7j', { rx, D: 16, field: 1.5 });
  const cable = { L: 11, f: 1, Th: 60.7, Tc: 16.58, eps: 0.6, cable: 0 }, coax = out('8l', cable);
  const of: Record<string, Inputs> = { X: { airflow: 2, pins: 8 }, z: {}, 16: { th, cut: 0 }, '1E': { airflow: 2, pins: 8, cut: 0 }, '1L': { th }, '1S': { th, airflow: 2 }, '1Z': {}, f: { th, cut: 0 }, AH: { pins: 8 }, AW: { th },
    '2J': { P: 5, a: 1.5 }, '2c': { P: 5, a: 1.5 }, '2q': { beam }, '2y': { beam }, 37: { beam, a: 1.5 }, '2R': { beam, a: 1.5 },
    '3o': {}, '3v': { fc: 1000, Q: 0.9, L }, 42: { ctl: { fc: 1000, Q: 0.9, active: null } }, 49: { d, L }, '4G': { d, L }, '4N': { d, L }, '4U': { d, L }, '5U': { peak: 5, cap: 10 }, '6P': { T: 2.2, h: 0, sim }, '6W': { sim }, '8B': {},
    '7c': lens, '7j': { ...lens, rx }, '7q': { D: 16, field: 1.5, rx, tr }, '7x': { rx, tr }, 84: { rx, D: 16 }, '8J': { rx, tr },
    '8l': cable, '8s': { d: coax }, '8z': { ...cable, d: coax }, '9E': { cable: 0 }, '9J': { t: 1, loss: coax.loss, od: 0 }, AP: { T: coax.T, cable: 0, Th: 60.7, Tc: 16.58, eps: 0.6 }, Bt: { flow: 'drag', place: 'web', at: 2.4 }, [named('iron')]: { recording: 'drag', drag: 7.4, late: 9, click: 3 }, [named('inside the graph')]: { inside: 'formula', change: 3, unseen: 20, formula: 4 } };
  expect(Object.keys(of).length + 4 + Object.keys(modules).length).toBe(Object.values(facets.query as Record<string, any>).filter((q) => q.source).length);
  for (const id in of) {
    const go = followed(model(id), { ...of[id], _ui: { tokens, size: [900, 700] } });
    go();
    for (const k in of[id]) { for (const v of others(of[id][k])) go({ [k]: v }); go({ [k]: of[id][k] }); }
  }
  for (const id in of) expect([id, check(model(id), { ...of[id], _ui: { tokens, size: [900, 700] } })]).toEqual([id, []]);
}, 20_000);

test('the examples in the instructions run, move and pass the check', () => {
  for (const { title, inputs, source } of LIVE_EXAMPLES) {
    expect([title, check(compile(source), { ...inputs, _ui })]).toEqual([title, []]);
    const m = wire(compile(source), { ...inputs, _ui });
    expect((m.flush() as any).made.length).toBeGreaterThan(3);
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
  const ids = Object.keys(facets.query).filter((n) => /Setup|defineModel/.test(facets.query[n].source ?? '') && !['#6I', '#6P', '#6W', '#9J'].includes(n));
  const wiring = Object.fromEntries(ids.map((n) => {
    const bind: string = facets.query[n].input.bind.replace(/_ui: .*/, '');
    return [n, { links: [...bind.matchAll(/(\w+): get\((#\w+)\.query\.value, 'data'/g)].map(([, field, node]) => [field, node] as [string, string]), lets: [...bind.matchAll(/(\w+): (#\w+)\.let\.value/g)].map(([, field, id]) => [field, id]) }];
  }));
  const values: Record<string, number> = Object.fromEntries(ids.flatMap((n) => wiring[n].lets.map(([, id]) => [id, facets.let[id].value])));
  const input = (n: string, only?: string[]) => Object.fromEntries(wiring[n].lets.filter(([, id]) => !only || only.includes(id)).map(([field, id]) => [field, values[id]]));
  let run = 0, owner = 0;
  // Each after those it reads, as the document hands them out.
  const rank = (n: string): number => 1 + Math.max(-1, ...wiring[n].links.map((l) => rank(l[1])));
  // What it reads of another is all that gives, as a formula hands it on.
  const linked = (m: LiveModels, n: string) => Object.fromEntries(wiring[n].links.map(([field, node]) => [field, Object.fromEntries([...(m as any).given.get(node)].flatMap(([k, o]: any) => (o.v === undefined ? [] : [[k, o.v]])))]));
  const give = (m: LiveModels, turns: Turn[]) => {
    const due = new Map(turns.map((t) => [t.node, t]));
    for (let r = 0; r < 8; r++) for (const n of ids.filter((n) => rank(n) === r)) {
      const t = due.get(n);
      if (!t) continue;
      m.run({ run: ++run, gone: [], turns: [{ ...t, fields: { ...t.fields, ...linked(m, n) } }] });
      for (const d of ids) if (!due.has(d) && wiring[d].links.some((l) => l[1] === n)) due.set(d, { node: d });
    }
  };
  const all = (n: string): Turn => ({ node: n, source: read(n), owner: ++owner, fields: { ...input(n), _ui: { tokens, size: [900, 700] } }, wants: { '*': 2 } });
  const drawn = (m: LiveModels) => new Map([...(m as any).held].flatMap(([n, h]: any) => { return [...h.model.records].map(([k, r]: any) => [`${n} ${k}`, plain(r)] as [string, any]); }));
  const page = new LiveModels();
  give(page, ids.map(all));
  const strokes: [string, string, string][] = [['#5b', 'scrub', 'peak-handle'], ['#5b', 'scrub', 'cap-pill'], ['#3v', 'drag', 'fc-pill'], ['#3v', 'drag', 'q-chip'], ['#7c', 'lens1', 'lens1'], ['#7c', 'rim2', 'rim2']];
  const move = (changed: string[]) => {
    const turns = ids.filter((n) => wiring[n].lets.some(([, id]) => changed.includes(id))).map((n) => ({ node: n, fields: input(n, changed) }));
    // Now and then what one drag moved comes in two answers.
    const cut = random() < 0.3 ? Math.floor(random() * turns.length) : turns.length;
    for (const part of [turns.slice(0, cut), turns.slice(cut)]) give(page, part);
  };
  for (let i = 0; i < 40; i++) {
    const r = random();
    if (r < 0.45) {
      const changed = [pick(Object.keys(values)), pick(Object.keys(values))];
      // The coax's metal is one of two.
      for (const id of changed) if (typeof values[id] === 'number') values[id] = id === '#8k' ? Math.floor(random() * 2) : facets.let[id].value * (0.8 + 0.4 * random()) + (facets.let[id].value ? 0 : random() * 4 - 2);
      move(changed);
    } else {
      const [node, name, key] = pick(strokes), at = [600, 400];
      for (const phase of ['move', 'move', random() < 0.3 ? 'cancel' : 'end'] as const) {
        const by = [random() * 60 - 30, random() * 60 - 30];
        let set: Record<string, number> = {};
        const pack = (page as any).pack, turn = pack.turn;
        pack.turn = (a: any) => { if (a.action) set = JSON.parse(a.action.set); turn.call(pack, a); };
        give(page, [{ node, actions: [{ name, args: { key, phase, start: at, current: [at[0] + by[0], at[1] + by[1]], delta: by, points: [], shift: false } as any }] }]);
        delete pack.turn;
        // What an action sets the document writes, and tells whoever reads it.
        const changed = wiring[node].lets.filter(([field]) => field in set);
        for (const [field, id] of changed) values[id] = set[field];
        if (changed.length) move(changed.map(([, id]) => id));
      }
    }
    if (i % 4) continue;
    const fresh = new LiveModels();
    give(fresh, ids.map(all));
    const now = drawn(page);
    for (const [k, r] of drawn(fresh)) if (!same(now.get(k), r)) throw new Error(`step ${i}: ${k} is ${JSON.stringify(now.get(k))?.slice(0, 200)}, afresh ${JSON.stringify(r).slice(0, 200)}`);
  }
});

test('a text that begins with a byte order mark keeps it on its way to a program', () => {
  const text = new TextEncoder().encode('\ufeffab'), n = text.length;
  // run 1, none gone, one turn: node '#1', no undo, nothing there, one field `s`, no actions.
  const batch = Uint8Array.of(1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 35, 49, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 115, 4, 0, 0, 0, 0, n, 0, 0, 0, ...text, 0, 0, 0, 0);
  expect(unpack(batch, () => null).turns[0].fields).toEqual({ s: '\ufeffab' });
});

test('an input that is one of a few names may refuse the others, in the setup and on the clock, and an action gets a key', () => {
  const one = (more: string) => compile(`defineModel(({ way }, ui) => { const step = (w) => ({ up: 1, down: -1 })[w] ?? (() => { throw new Error('no way ' + w); })(), n = ui.state(ui.untrack(() => step(way())));
    ui.tick(() => { n.update((x) => x + step(way())); }); return { actions: { press: (it) => { ${more} return {}; } }, scene: ui.circle({ key: 'dot-7', cx: 0, cy: 0, r: () => 5 + step(way()), drag: { action: 'press' } }) }; })`);
  expect(check(one("if (!it.key.startsWith('dot-')) throw new Error('whose?');"), { way: 'up' })).toEqual([]);
  // `meta` is the key on the keyboard, and not what the shape carries.
  expect(check(one('it.meta.block.length;'), { way: 'up' }).join()).toContain('the action "press" failed');
});

test('what fails on a value that the program takes is said, though its picture fails too', () => {
  const of = (body: string) => check(compile(`defineModel(({ x }, ui) => { const n = ui.state(0); ${body} })`), { x: 1 }).join('\n');
  expect(of(`ui.tick(() => {}, { while: () => running() }); return { outputs: { x: () => x() } };`)).toContain('`while` of a ui.tick failed: running is not defined');
  expect(of(`ui.tick(() => { nowhere(); }); return { outputs: { x: () => x() } };`)).toContain('a ui.tick failed: nowhere is not defined');
  // What it breaks itself.
  expect(of(`return { actions: { spoil() { n.set(1); } }, scene: ui.circle({ key: 'c', cx: 0, cy: 0, r: () => n() ? missing() : 5 }) };`)).toContain('missing is not defined');
  expect(of(`ui.tick(() => n.update((v) => v + 1)); const xs = [1, 2]; return { scene: ui.circle({ key: 'c', cx: 0, cy: 0, r: () => xs[n()].toFixed() * 1 }) };`)).toContain('after a ui.tick');
  // A name that it does not know, written by its own action, and not by the check.
  expect(check(compile(`defineModel(({ mode }, ui) => { const n = ui.state(0), modes = { small: { r: 1 } }; ui.tick(() => {}, { while: () => modes[mode()].r > 0 }); return { actions: { spoil() { return { set: { mode: 'typo' } }; } }, outputs: { n: () => n() } }; })`), { mode: 'small' }).join()).toContain('`while` of a ui.tick failed');
  // An action that needs an argument is called without: what comes of that is no fault.
  expect(check(compile(`defineModel(({ x }, ui) => { const tab = ui.state('a'), T = { a: { r: 1 }, b: { r: 2 } }; return { actions: { choose({ id }) { tab.set(id); } }, scene: ui.circle({ key: 'c', cx: 0, cy: 0, r: () => T[tab()].r * x() }) }; })`), { x: 1 })).toEqual([]);
  // A name that only a step reads.
  expect(check(compile(`defineModel(({ mode }, ui) => { const n = ui.state(0), V = { slow: { v: 1 } }; ui.tick(() => { n.set(n() + V[mode()].v); }); return { outputs: { n: () => n() } }; })`), { mode: 'slow' })).toEqual([]);
  // A name that only the clock reads, and that it does not know.
  expect(check(compile(`defineModel(({ mode }, ui) => { const n = ui.state(0), ends = { slow: { end: 9 } }; ui.tick(() => n.set(n() + 1), { while: () => n() < ends[mode()].end }); return { outputs: { n: () => n() } }; })`), { mode: 'slow' })).toEqual([]);
  expect(of(`return { actions: { spoil() { n.set(1); }, reset() { n.reset(); } }, scene: ui.circle({ key: 'c', cx: 0, cy: 0, r: () => { if (n()) throw new Error('spoilt'); return x(); } }) };`)).toContain('the action "reset" failed');
});
