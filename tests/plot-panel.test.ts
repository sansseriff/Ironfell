import { expect, test } from 'bun:test';
import { compile, wire } from '../src-ui/model/live';
import { ui } from '../src-ui/model/scene';
import { drawn } from './draw-scene';

const box: [number, number, number, number] = [10, 20, 120, 80];
const frame = () =>
  ui.plot({
    key: 'p',
    box,
    x: { domain: [1, 100], scale: 'log' },
    y: { domain: [0, 10] },
    right: { domain: [0, 100] },
  });

test('log ticks and curve intersections use projected coordinates, including gaps', () => {
  const p = frame();
  expect([p.X(10), p.Y(5), p.R(50)]).toEqual([70, 60, 60]);
  expect(p.curve('line', [1, 10, 100], [-5, 5, 15])).toMatchObject({ xy: [40, 100, 70, 60, 100, 20] });
  expect(p.curve('line', [1, 10, 0, 10, 100], [0, 5, 0, 5, 10])).toMatchObject({
    xy: [10, 100, 70, 60, NaN, NaN, 70, 60, 130, 20],
  });
  expect(() => ui.plot({ key: 'p', box, x: { domain: [0, 100], scale: 'log' }, y: { domain: [0, 1] } })).toThrow(
    /bounds/,
  );
  expect(() => ui.plot({ key: 'p', box, x: { domain: [0, 100], step: 0 }, y: { domain: [0, 1] } })).toThrow(/interval/);
});
test('bands share a boundary, right-axis data and reference lines meet the same mark', () => {
  const p = frame();
  const [a, b] = p.stack(
    [1, 100],
    [
      ['a', [2, 3], 'red'],
      ['b', [3, 2], 'blue'],
    ],
  );
  expect(a).toMatchObject({ d: 'M10,84 L130,76 L130,100 L10,100 Z' });
  expect(b).toMatchObject({ d: 'M10,60 L130,60 L130,76 L10,84 Z' });
  expect(p.curve('right', [1, 100], [50, 50], {}, true)).toMatchObject({ xy: [10, 60, 130, 60] });
  expect(p.reference('target', 'y', 5)).toMatchObject({ y1: 60, y2: 60 });
  const pt = p.point('pt', 10, 5, { stroke: 'blue', fill: 'white', drag: { action: 'move' } });
  expect(pt).toMatchObject({ cx: 70, cy: 60, inert: false });
  expect(drawn([pt], { actions: { move() {} } })[0].drag).toBeDefined();
});
test('linked live histories use a moving window without joining clipped endpoints', () => {
  const panel = (last: number) =>
    ui.plot({ key: 'h', box, x: { domain: [last - 100, last], step: 25 }, y: { domain: [0, 1] } });
  const a = panel(175),
    b = panel(200);
  expect(a.X(150) - b.X(150)).toBe(30);
  expect(b.curve('history', [50, 100, 200, 250], [0, 0, 1, 1])).toMatchObject({ xy: [10, 100, 130, 20] });
  expect(b.grid.some((g) => g.kind === 'text' && g.content === '200')).toBe(true);
});

test('a moving window with no visible samples keeps its axes, and null splits a linear curve', () => {
  const p = ui.plot({ key: 'p', box: [0, 0.1, 4, 5], x: { domain: [0, 4] }, y: { domain: [0, 1] } });
  const gap = JSON.parse('[1,1,null,1,1]');
  expect(p.curve('edge', [0, 1, 2, 3, 4], gap)).toMatchObject({ xy: [0, 0.1, 1, 0.1, NaN, NaN, 3, 0.1, 4, 0.1] });
  const empty = [
    p.curve('off', [10, 20], [0, 1]),
    p.curve('single', [0], [1]),
    p.reference('out', 'x', -1),
    frame().reference('zero', 'x', 0),
    p.reference('missing', 'y', gap[2]),
  ];
  expect(drawn(empty).map((row) => row['path.d'])).toEqual(empty.map(() => ''));
});

test('bands clip both boundaries, skip log zero and do not bridge gaps', () => {
  const p = frame();
  expect(p.band('b', [0.1, 1000], -1, [12, 12], 'red')).toMatchObject({ d: 'M10,100 L10,20 L130,20 L130,100 Z' });
  const broken = p.band('b', [1, 2, 3, 4, 5], 0, [3, 4, NaN, 5, 5], 'red');
  expect(broken.kind === 'path' && broken.d?.match(/M/g)?.length).toBe(2);
  const q = ui.plot({ key: 'l', box, x: { domain: [0, 1] }, y: { domain: [1, 10], scale: 'log' } });
  expect(q.band('b', [0, 1], 0, [5, 6], 'red')).toMatchObject({ d: '' });
});

test('fractional labels preserve their precision, explicit ticks stay in bounds and short log spans have labels', () => {
  const p = ui.plot({
    key: 'p',
    box,
    x: { domain: [0, 1], step: 0.25 },
    y: { domain: [0, 10], ticks: [-5, 2.5, 7.5, 50] },
  });
  expect(p.grid.flatMap((g) => (g.kind === 'text' ? [g.content] : []))).toEqual([
    '2.5',
    '7.5',
    '0',
    '0.25',
    '0.5',
    '0.75',
    '1',
  ]);
  const log = ui.plot({ key: 'p', box, x: { domain: [2, 8], scale: 'log' }, y: { domain: [0, 1] } });
  expect(log.grid.filter((g) => g.key.startsWith('p-x-label')).length).toBeGreaterThan(1);
});

// Exercise the actual demo kernels at the extremes of their controls.
const source = (id: string): string => JSON.parse(require('node:fs').readFileSync(new URL('../src-ui/demo/demo.json', import.meta.url), 'utf8')).facets.query[id].source;
/** Every token its text names, white. */
const tokens = (s: string) => [...s.matchAll(/@([a-z0-9-]+)/g)].map((m) => [m[1], [1, 1, 1, 1]]).concat(['grid', 'axis', 'muted', 'ink', 'ink-2'].map((k) => [k, [1, 1, 1, 1]]));
const demoModel = (id: string, inputs: Record<string, unknown>) => { const m = wire(compile(source(id)), { ...inputs, _ui: { tokens: tokens(source(id)), size: [0, 0] } }), f = m.flush(); if (f.errors) throw new Error(f.errors[0]); return m; };

test('Ising with a field keeps all 400 samples and updates the lower limit', () => {
  const _ui = { tokens: [], size: [600, 300] };
  const simulation = wire(compile(source('#6I')), { T: 1, h: 1, running: true, _ui });
  simulation.act('cold', {});
  for (let t = 0; t < 420; t++) simulation.tick(1 / 30);
  simulation.flush();
  const energy = wire(compile(source('#6W')), { sim: simulation.outputs, _ui });
  energy.flush();
  const d = energy.outputs as any;
  expect(d.floor).toBe(-3);
  expect(Math.max(...d.es)).toBeLessThan(-2);
  const panel = demoModel('#Au', { kind: 'panel', w: 292, h: 128, x: [d.from, d.last], y: [d.floor, 0], sx: 'linear', sy: 'linear', dx: 0, dy: 0, xlabel: '', ylabel: '', labels: true, xs: d.xs, ys: d.es, lines: d.energy });
  const curve = panel.records.get(panel.order().at(-1)!) as any;
  expect(curve['path.d'].length).toBe(800);
});

test('the 40 inch brass cable stays on its trade-off curve at 10 GHz', () => {
  const inputs = { L: 40, f: 10, Th: 60.7, Tc: 16.58, eps: 0, cable: 0 };
  const d = demoModel('#8l', inputs).outputs;
  const model = demoModel('#96', { d, L: 40, cable: 0 });
  const at = (key: string) => [...model.records.values()].find((r) => r.key === key) as any;
  const dot = at('dot'), centre = [dot['transform2d.x'], dot['transform2d.y']];
  expect(centre[0]).toBeLessThanOrEqual(1544);
  expect(at('curve0')['path.d'].at(-2)).toBeCloseTo(centre[0]);
  expect(model.act('slide', { current: centre, phase: 'end' } as any)).toEqual({ L: 40, cable: 0 });
});
