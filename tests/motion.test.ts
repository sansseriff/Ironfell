// std:motion: what is between two states follows from the keys of their shapes, and lines stay at what they join.
import { expect, test } from 'bun:test';
import { compile, wire } from '../src-ui/model/live';

const motion = await Bun.file('core/iron_document/src/std/motion.module.js').text();
type Shape = Record<string, any>;
const play = (states: string, draw: string) => {
  const m = wire(compile(`//@imports ${JSON.stringify({ 'std:motion': motion })}\nimport { join, steps, trace } from 'std:motion'; const box = (ui, key, x, y, more) => ui.rect({ key, x, y, width: 20, height: 20, fill: '#000000', ...more });
defineModel(({ at }, ui) => ({ scene: steps(ui, ${states}, at, ${draw}) }));`), { at: 0, _ui: { tokens: [['muted', '#94a3b8']] } });
  return (at: number) => { m.set({ at }); const f = m.flush(); if (f.errors) throw new Error(f.errors.join('; ')); return new Map([...(m as unknown as { records: Map<string, Shape> }).records].map(([k, v]) => [k, { ...v }])); };
};
/** Where a line begins and ends. */
const ends = (it: Shape) => { const n = String(it['path.d']).match(/-?[\d.]+(?:e-?\d+)?/g)!.map(Number); return [n[0], n[1], n[4], n[5]].map((x) => Math.round(x)); };

test('what is in both states goes there with its size and colours, and what comes or goes fades', () => {
  const at = play(`[{ x: 0, fill: '#000000', old: true }, { x: 100, fill: '#ff0000' }]`, `(s) => [box(ui, 'a', s.x, 0, { fill: s.fill }), s.old && box(ui, 'old', 0, 50), !s.old && box(ui, 'new', 0, 90)]`);
  const half = at(0.3);
  expect([half.get('a')!['transform2d.x'], half.get('a')!['fill.color'], half.get('old')!['appearance.opacity'], half.get('new')!['appearance.opacity']]).toEqual([50, '#800000ff', 0.5, 0.5]);
  // Then it stands, and the next state is the same picture.
  expect([at(0.7).get('a')!['transform2d.x'], at(1).get('a')!['transform2d.x'], [...at(1).keys()]]).toEqual([100, 100, ['a', 'new']]);
  expect(at(0.3)).toEqual(half);
});

test('other words fade in where the old ones were, and are never two at once', () => {
  const at = play(`[{ t: 'one' }, { t: 'two' }]`, `(s) => ui.text({ key: 'note', x: 0, y: 0, content: s.t })`);
  const seen = [0, 0.15, 0.45, 1].map((x) => { const n = at(x).get('note')!; return [n['text.content'], n['appearance.opacity'] ?? 1]; });
  expect(seen.map((s) => s[0])).toEqual(['one', 'one', 'two', 'two']);
  expect([seen[0][1], seen[3][1], seen[1][1] < 1, seen[1][1] > 0]).toEqual([1, 1, true, true]);
});

test('a line goes from edge to edge, moves with its shapes, and is the same one when a tree turns', () => {
  // p over x over y, then p over y over x: x and y change places in height only.
  const at = play(`[{ y: { p: 0, x: 100, y: 200 }, in: [['p', 'x'], ['x', 'y']] }, { y: { p: 0, x: 200, y: 100 }, in: [['p', 'y'], ['y', 'x']] }]`,
    `(s) => [s.in.map(([a, b]) => join(a, b)), Object.entries(s.y).map(([k, y]) => box(ui, k, k === 'p' ? 100 : k === 'x' ? 200 : 300, y))]`);
  const first = at(0), half = at(0.3), then = at(1);
  expect([...first.keys()]).toEqual(['join-p-x', 'join-x-y', 'p', 'x', 'y']);
  expect(ends(first.get('join-x-y')!)).toEqual([220, 120, 300, 200]);
  // Halfway the two are level, and the line between them is level and whole; the one from above is on its way from x to y.
  expect([ends(half.get('join-x-y')!), half.get('join-x-y')!['appearance.opacity'] ?? 1]).toEqual([[220, 160, 300, 160], 1]);
  expect([...half.keys()]).toEqual(['join-p-x', 'join-x-y', 'p', 'x', 'y']);
  expect([...then.keys()].slice(0, 2)).toEqual(['join-p-y', 'join-y-x']);
});

test('a shape has what it gets only later, keeps its place in the pile, and a join to nothing says so', () => {
  const at = play(`[{}, { stroke: '#ff0000' }, {}]`, `(s, k) => [box(ui, 'a', k * 10, 0, s), box(ui, 'b', 0, 0)]`);
  at(0); at(0.5);
  expect([at(1).get('a')!['stroke.color'], [...at(1.3).keys()], at(2).get('a')!['stroke.color']]).toEqual(['#ff0000ff', ['a', 'b'], '#00000000']);
  expect(() => play(`[{}]`, `() => [join('a', 'b'), box(ui, 'a', 0, 0)]`)(0)).toThrow('a join goes to "b", and no shape has that key');
});

test('paths and points move too, and what would be lost is said', () => {
  const at = play(`[{ d: 'M0 0L10 0', p: [[0, 0], [10, 0]] }, { d: 'M0 0L10 20', p: [[0, 0], [10, 20]] }]`, `(s) => [ui.path({ key: 'd', d: s.d, stroke: '#000000' }), ui.polyline({ key: 'p', points: s.p, stroke: '#000000' })]`);
  expect(at(0.3).get('d')!['path.d']).toBe('M0 0L10 10');
  expect(JSON.stringify(at(0.3).get('p')!['path.d'])).toContain('10');
  expect(() => play(`[{}]`, `() => [box(ui, 'a', 0, 0), box(ui, 'a', 9, 0)]`)(0)).toThrow('two shapes of one state have the key "a"');
  expect(() => play(`[1, 2].map((n) => ({ n }))`, `(s) => (s.n === 1 ? box(ui, 'a', 0, 0) : ui.circle({ key: 'a', cx: 0, cy: 0, r: 4 }))`)(0.1)).toThrow('"a" is a rect and then a circle');
});

test('what draw reads beside its state is followed, arcs keep their flags, and dots move', () => {
  const m = wire(compile(`//@imports ${JSON.stringify({ 'std:motion': motion })}\nimport { steps } from 'std:motion'; const same = {};
defineModel(({ at, w }, ui) => ({ scene: steps(ui, [same, same, same], at, (s, k) => [ui.rect({ key: 'a', x: 10 * k, y: 0, width: w(), height: 9 }), ui.points({ key: 'p', xy: Float32Array.of(0, k) }), ui.path({ key: 'd', d: 'M0 0 A20 20 0 ' + (k ? '1 1' : '0 0') + ' 20 ' + 20 * k })]) }));`), { at: 0, w: 20 });
  const see = (change: Record<string, unknown>) => { m.set(change); const f = m.flush(); if (f.errors) throw new Error(f.errors.join('; ')); const r = (m as unknown as { records: Map<string, Shape> }).records; return [r.get('a')!['transform2d.x'], r.get('a')!['size.w'], r.get('d')!['path.d'], [...(r.get('p')!['path.d'] as { dots: Float32Array }).dots]]; };
  expect(see({ at: 0 }).slice(0, 2)).toEqual([0, 20]);
  expect(see({ w: 30 }).slice(0, 2)).toEqual([0, 30]);
  expect(see({ at: 1 }).slice(0, 2)).toEqual([10, 30]);
  expect(see({ at: 0.29 })[2]).toMatch(/^M0 0 A20 20 0 0 0 20 9\.\d+$/);
  expect(see({ at: 0.3 })).toEqual([5, 30, 'M0 0 A20 20 0 1 1 20 10', [0, 0.5]]);
});

/** A leaf that says this says nothing. */
const USUAL: Shape = { 'appearance.opacity': 1, 'stroke.color': '#00000000', 'stroke.width': 1, 'stroke.dash': '', 'font.weight': 400, 'font.size': 14, 'text.anchor': 'start', 'text.baseline': 'alphabetic', 'corners.tl': 0, 'corners.tr': 0, 'corners.br': 0, 'corners.bl': 0 };
test('at a whole number it is the plain picture, whatever was seen before', () => {
  let seed = 5; const dice = (n: number) => (seed = (seed * 48271) % 2147483647) % n, pick = <T,>(of: T[]) => of[dice(of.length)];
  const some = (props: Record<string, unknown[]>) => Object.fromEntries(Object.entries(props).filter(() => dice(2)).map(([k, v]) => [k, pick(v)]));
  const paint = { fill: ['#ff0000', 'none', '#00ff0080'], stroke: ['#0000ff', 'none'], strokeWidth: [1, 3], opacity: [0.3, 1], strokeDasharray: ['4 4', '6 2'] };
  let wrong = 0, looks = 0;
  for (let round = 0; round < 60; round++) {
    const kinds = [0, 1, 2, 3, 4, 5].map(() => pick(['rect', 'circle', 'text', 'line', 'path', 'polyline']));
    const states = Array.from({ length: 5 }, () => kinds.map((kind, key) => ({ kind, key, on: dice(4) > 0, n: dice(9), ...some(paint), ...(kind === 'rect' ? some({ rx: [4, 9] }) : kind === 'text' ? some({ fontSize: [9, 20], fontWeight: [400, 600], textAnchor: ['middle', 'end'], dominantBaseline: ['middle', 'hanging'] }) : {}) })).sort(() => dice(3) - 1));
    const source = (scene: string) => `//@imports ${JSON.stringify({ 'std:motion': motion })}\nimport { steps } from 'std:motion'; const states = ${JSON.stringify(states)}, draw = (ui) => (s) => s.filter((o) => o.on).map(({ on, n, kind, ...o }) => ui[kind]({ ...o, ...({ rect: { x: n, y: 2, width: 20, height: 9 }, circle: { cx: n, cy: 2, r: 5 }, text: { x: n, y: 1, content: 'word ' + n }, line: { x1: n, y1: 0, x2: 9, y2: 9 }, path: { d: n % 2 ? 'M0 0L' + n + ' 5' : 'M1 1H' + n }, polyline: { points: [[0, 0], [n, 9]] } })[kind] }));
defineModel(({ at }, ui) => ({ scene: ${scene} }));`;
    const open = (scene: string, at: number) => { const m = wire(compile(source(scene)), { at }); return (x: number) => { m.set({ at: x }); const f = m.flush(); if (f.errors) throw new Error(f.errors.join('; ')); return [...(m as unknown as { records: Map<string, Shape> }).records.values()].map(({ inert: _, ...r }) => r); }; };
    const see = open('steps(ui, states, at, draw(ui))', 0);
    for (let i = 0; i < 20; i++) {
      see(dice(400) / 100);
      const k = dice(5), told = (all: Shape[]) => JSON.stringify(all.map((r) => Object.entries(r).filter(([n, v]) => v !== USUAL[n] && !(n === 'fill.color' && v === (r.kind === 'text' ? '#111111ff' : '#000000ff'))).sort(([a], [b]) => (a < b ? -1 : 1))));
      const got = told(see(k)), plain = told(open(`draw(ui)(states[${k}])`, 0)(0));
      looks++;
      if (got !== plain && wrong++ < 2) console.log(got, '\n', plain);
    }
  }
  expect([wrong, looks]).toEqual([0, 1200]);
});

test('what steps cannot move is said', () => {
  expect(() => play(`[{}]`, `() => [ui.group({ key: 'g', children: [box(ui, 'a', 0, 0)] })]`)(0)).toThrow('no groups');
  expect(() => play(`[{}]`, `() => [ui.line({ key: 'l', x1: 0, y1: 0, x2: 9, y2: 9, stroke: '#000000' }), box(ui, 'a', 0, 0), join('a', 'l')]`)(0)).toThrow('a join goes to "l", a line');
  const at = play(`[1, 2]`, `(s) => [join(1, 2), box(ui, 1, 0, 0), box(ui, 2, 90 * s, 0), ui.path({ key: 'p', d: s === 1 ? 'M0 0L5 5' : 'M0 0H9', stroke: '#000000' })]`);
  expect([at(0.29).get('p')!['path.d'], at(0.9).get('p')!['path.d'], ends(at(1).get('join-1-2')!)]).toEqual(['M0 0L5 5', 'M0 0H9', [20, 10, 180, 10]]);
});

test('a kind that changes between two whole numbers, what is left out, and flags that stand together', () => {
  const at = play(`[{ n: 1 }, { n: 2, w: 9, f: 40 }]`, `(s) => [s.n === 1 ? box(ui, 'a', 0, 0) : ui.circle({ key: 'a', cx: 0, cy: 0, r: 4 })]`);
  at(0); at(1);
  expect([at(0).get('a')!.kind, at(1).get('a')!.kind]).toEqual(['rect', 'circle']);
  const half = play(`[{}, { strokeWidth: 9, fontSize: 40 }, {}]`, `(s) => [ui.line({ key: 'l', x1: 0, y1: 0, x2: 9, y2: 9, stroke: '#000000', strokeWidth: s.strokeWidth ?? undefined }), ui.text({ key: 't', x: 0, y: 0, content: 'a', ...(s.fontSize && { fontSize: s.fontSize }) })]`);
  expect([half(0.3).get('l')!['stroke.width'], Math.round(half(1.3).get('l')!['stroke.width'] * 1e6) / 1e6, half(0.3).get('t')!['font.size']]).toEqual([5, 5, 27]);
  const arc = play(`[{ x: 20 }, { x: 40 }]`, `(s) => ui.path({ key: 'p', d: 'M0 0A30 30 0 01 20 10 30 30 0 0150 ' + s.x, stroke: '#000000' })`);
  expect(arc(0.3).get('p')!['path.d']).toBe('M0 0A30 30 0 0 1 20 10 30 30 0 0 1 50 30');
});

test('an arrow that comes, a line that turns round, and a raster that gets a row', () => {
  const two = (joins: string) => play(`[1, 2]`, `(s) => [box(ui, 'a', 0, 0), box(ui, 'b', 100, 0), ${joins}]`);
  const arrow = two(`join('a', 'b', { arrow: s === 2 })`);
  expect([0.1, 0.5].map((x) => arrow(x).get('join-a-b')!['path.d'].includes('L'))).toEqual([false, true]);
  // The bend is to the left of the way it goes, so the line passes through straight.
  const bent = two(`s === 1 ? join('a', 'b', { bend: 20 }) : join('b', 'a', { bend: 20 })`), aside = (x: number) => Math.round(Number(String(bent(x).get(x === 1 ? 'join-b-a' : 'join-a-b')!['path.d']).match(/Q[^ ]+ (-?[\d.]+)/)![1]));
  expect([0, 0.3, 0.6, 1].map(aside)).toEqual([-10, 10, 30, 30]);
  const raster = play(`[2, 3]`, `(rows) => ui.raster({ key: 'r', x: 0, y: 0, width: 40, height: 40, cols: 2, rows, values: Array(rows * 2).fill(0.5) })`);
  expect([0.29, 0.31].map((x) => [raster(x).get('r')!['raster.rows'], raster(x).get('r')!['raster.values'].length])).toEqual([[2, 4], [3, 6]]);
});

test('a line that turns round and gets an arrow has it at the end it goes to', () => {
  const at = play(`[1, 2]`, `(s) => [box(ui, 'a', 0, 0), box(ui, 'b', 100, 0), s === 1 ? join('a', 'b') : join('b', 'a', { arrow: true, bend: 20 })]`);
  const tip = (x: number) => Math.round(Number(String([...at(x)].find(([k]) => k.startsWith('join'))![1]['path.d']).match(/L(-?[\d.]+)/)?.[1]));
  expect([at(0.2).get('join-a-b')!['path.d'].includes('L'), tip(0.4), tip(0.8), tip(1)]).toEqual([false, 22, 22, 22]);
});

test('every number that need not be given moves from what it is without', () => {
  const d = "d: 'M0 0L5 5', stroke: '#000000'", mesh = "shape: 'box'", grid = 'cols: 2, rows: 3, values: [0, 0, 0, 0, 0, 0]', box = 'x: 0, y: 0, width: 9, height: 9';
  const cases: [string, string, string, string, number, string?][] = [
    ['path', d, 'x', '100', 50, 'transform2d.x'], ['path', d, 'y', '100', 50, 'transform2d.y'], ['raster', grid, 'x', '100', 50, 'transform2d.x'],
    ['raster', grid, 'width', '10', 6, 'size.w'], ['raster', grid, 'height', '9', 6, 'size.h'], ['rect', box, 'borderRadius', '8', 4, 'corners.tl'], ['rect', box, 'rx', '8', 4, 'corners.tl'],
    ['points', 'xy: new Float32Array([1, 2])', 'diameter', '7', 5, 'stroke.width'], ['rect', `${box}, stroke: '#000000'`, 'strokeWidth', '9', 5, 'stroke.width'], ['text', "x: 0, y: 0, content: 'a'", 'fontSize', '40', 27, 'font.size'], ['text', "x: 0, y: 0, content: 'a'", 'fontWeight', '800', 600, 'font.weight'],
    ['mesh3d', mesh, 'pos', '[8, 0, 0]', 4, 'transform3d.x'], ['mesh3d', mesh, 'rot', '[0, 8, 0]', 4, 'transform3d.ry'], ['mesh3d', mesh, 'scale', '[1, 1, 9]', 5, 'transform3d.sz'],
  ];
  const wrong = cases.flatMap(([kind, own, name, value, half, leaf]) => [[1, 2], [2, 1]].flatMap(([a, b]) => {
    const got = play(`[${a}, ${b}]`, `(s) => ui.${kind}({ key: 'k', ${own}, ...(s === 2 && { ${name}: ${value} }) })`)(0.3).get('k')![leaf!];
    return Math.abs(got - half) < 1e-9 ? [] : [`${kind} ${name}: ${got}, not ${half}`];
  }));
  expect(wrong).toEqual([]);
});
