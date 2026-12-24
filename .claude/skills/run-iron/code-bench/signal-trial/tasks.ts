/**
 * The trial's 30 tasks (plans/specs/one-graph.md, `OG-2`): small models of kinds the demo and the
 * instructions do not show. Each has a reference in both styles: `run` is what the hidden session
 * compares with, `live` shows that the task can be done with signals (tests/signal-trial.test.ts).
 */
import type { Random, Task } from './subject';

const int = (r: Random, a: number, b: number) => a + Math.floor(r() * (b - a + 1));
const real = (a: number, b: number) => (r: Random) => a + r() * (b - a);
const one = <T,>(...a: T[]) => (r: Random) => a[int(r, 0, a.length - 1)];
const flip = (k: string) => (_: Random, now: any) => !now[k];
/** Some of `all`, in any order. */
const some = <T,>(all: T[], least = 0) => (r: Random) => all.map((x) => [r(), x] as const).sort((a, b) => a[0] - b[0]).map((x) => x[1]).slice(0, int(r, least, all.length));
const colours = ['@series-1', '@series-2', '@series-3', '@series-4', '@series-5'];

export const TASKS: Task[] = [
  {
    id: 'gauge', title: 'Dial gauge',
    brief: `A dial gauge centred at (150, 150). Inputs: value, min, max, limit (numbers) and unit (text).
- needle: a line from the centre to radius 100. It points left at min, straight up halfway, right at max, and stops at the ends when value is outside. Its stroke is '@warn' while value is above limit, else '@accent'.
- reading: a text with the value to one decimal, a space and the unit ("42.0 psi"), filled with the same colour as the needle.
Output fraction: where the needle is, 0 at min to 1 at max.`,
    inputs: { value: 42, min: 0, max: 120, limit: 90, unit: 'psi' },
    vary: { value: real(-20, 150), min: real(-10, 10), max: real(100, 200), limit: real(20, 120), unit: one('psi', 'bar', 'kPa') },
    contract: [[/^needle$/, 'ends stroke'], [/^reading$/, 'text fill']],
    lib: `const at = (v, a, b) => Math.min(1, Math.max(0, (v - a) / (b - a)));\n`,
    run: `function run({ value, min, max, limit, unit }, ui) {
  const f = at(value, min, max), a = Math.PI * (1 - f), c = value > limit ? '@warn' : '@accent';
  return { data: { fraction: f }, scene: [
    ui.line({ key: 'needle', x1: 150, y1: 150, x2: 150 + 100 * Math.cos(a), y2: 150 - 100 * Math.sin(a), stroke: c }),
    ui.text({ key: 'reading', x: 150, y: 190, content: value.toFixed(1) + ' ' + unit, fill: c })] };
}`,
    live: `defineModel(({ value, min, max, limit, unit }, ui) => {
  const f = ui.derived(() => at(value(), min(), max())), a = () => Math.PI * (1 - f()), c = () => value() > limit() ? '@warn' : '@accent';
  return { outputs: { fraction: f }, scene: [
    ui.line({ key: 'needle', x1: 150, y1: 150, x2: () => 150 + 100 * Math.cos(a()), y2: () => 150 - 100 * Math.sin(a()), stroke: c }),
    ui.text({ key: 'reading', x: 150, y: 190, content: () => value().toFixed(1) + ' ' + unit(), fill: c })] };
});`,
  },
  {
    id: 'ranking', title: 'Sorted bars',
    brief: `A bar chart that keeps its bars sorted. Inputs: rows, a list of { id, label, v } with v > 0 (it may be empty), and max, the value of a full bar.
Rows are drawn from the largest v to the smallest (equal ones keep the input's order), row i (from 0) at y = 40 + 28 i.
- bar-<id>: a rect at x = 120, that y, 20 high, 400 v / max wide, filled '@accent' for the largest and '@series-1' for the rest.
- name-<id>: a text with the label. value-<id>: a text with v rounded to a whole number.
Outputs: top, the id of the largest (null when there are no rows), and total, the sum of v.`,
    inputs: { rows: [{ id: 'a', label: 'Oak', v: 30 }, { id: 'b', label: 'Ash', v: 55 }, { id: 'c', label: 'Elm', v: 12 }], max: 100 },
    vary: { rows: (r) => some(['a', 'b', 'c', 'd', 'e', 'f'])(r).map((id) => ({ id, label: 'Tree ' + id + int(r, 1, 3), v: 1 + r() * 90 })), max: real(90, 200) },
    contract: [[/^bar-/, 'box fill'], [/^name-/, 'text'], [/^value-/, 'text']],
    run: `function run({ rows, max }, ui) {
  const s = [...rows].sort((a, b) => b.v - a.v);
  return { data: { top: s[0] ? s[0].id : null, total: rows.reduce((t, r) => t + r.v, 0) }, scene: s.flatMap((r, i) => [
    ui.rect({ key: 'bar-' + r.id, x: 120, y: 40 + 28 * i, width: 400 * r.v / max, height: 20, fill: i ? '@series-1' : '@accent' }),
    ui.text({ key: 'name-' + r.id, x: 20, y: 54 + 28 * i, content: r.label }), ui.text({ key: 'value-' + r.id, x: 540, y: 54 + 28 * i, content: String(Math.round(r.v)) })]) };
}`,
    live: `defineModel(({ rows, max }, ui) => {
  const s = ui.derived(() => [...rows()].sort((a, b) => b.v - a.v));
  return { outputs: { top: () => s()[0]?.id ?? null, total: () => rows().reduce((t, r) => t + r.v, 0) }, scene: ui.each(s, r => r.id, (r, id, i) => [
    ui.rect({ key: 'bar-' + id, x: 120, y: () => 40 + 28 * i(), width: () => 400 * r().v / max(), height: 20, fill: () => i() ? '@series-1' : '@accent' }),
    ui.text({ key: 'name-' + id, x: 20, y: () => 54 + 28 * i(), content: () => r().label }), ui.text({ key: 'value-' + id, x: 540, y: () => 54 + 28 * i(), content: () => String(Math.round(r().v)) })]) };
});`,
  },
  {
    id: 'tank', title: 'Filling tank', clock: true, press: ['drain'],
    brief: `A water tank simulated over time. Inputs: inflow (litres per second), valve (0 to 1), running.
The volume starts at 50 litres. The outflow is 4 × valve × √volume litres per second. Each step of dt seconds changes the volume by (inflow − outflow) × dt, with the outflow of the volume before the step, and keeps it between 0 and 100.
- water: a rect at x = 40, 120 wide, 2 px high per litre, its bottom edge at y = 260.
- level: a text with the volume as a whole percentage of 100 litres ("57%").
- alarm: a rect that is there only while the volume is above 90 litres.
Action drain: empties the tank. Outputs: volume, and outflow for the volume now.`,
    inputs: { inflow: 60, valve: 0.3, running: true },
    vary: { inflow: real(0, 300), valve: real(0, 1), running: flip('running') },
    contract: [[/^water$/, 'box'], [/^level$/, 'text'], [/^alarm$/, '']],
    run: `defineModel({ state: () => ({ v: 50, t: null }), actions: { drain(a, i, s) { s.v = 0; } },
  run({ inflow, valve, t }, ui, s) {
    const out = () => 4 * valve * Math.sqrt(s.v);
    if (s.t !== null && t !== s.t) s.v = Math.min(100, Math.max(0, s.v + (inflow - out()) * (t - s.t)));
    s.t = t;
    return { data: { volume: s.v, outflow: out() }, scene: [ui.rect({ key: 'water', x: 40, y: 260 - 2 * s.v, width: 120, height: 2 * s.v }), ui.text({ key: 'level', x: 100, y: 290, content: Math.round(s.v) + '%' }), s.v > 90 && ui.rect({ key: 'alarm', x: 40, y: 20, width: 120, height: 20, fill: '@warn' })] };
  } });`,
    live: `defineModel(({ inflow, valve, running }, ui) => {
  const v = ui.state(50), out = () => 4 * valve() * Math.sqrt(v());
  ui.tick(dt => v.set(Math.min(100, Math.max(0, v() + (inflow() - out()) * dt))), { while: running });
  return { outputs: { volume: v, outflow: out }, actions: { drain() { v.set(0); } }, scene: [ui.rect({ key: 'water', x: 40, y: () => 260 - 2 * v(), width: 120, height: () => 2 * v() }), ui.text({ key: 'level', x: 100, y: 290, content: () => Math.round(v()) + '%' }),
    ui.when(() => v() > 90, () => ui.rect({ key: 'alarm', x: 40, y: 20, width: 120, height: 20, fill: '@warn' }))] };
});`,
  },
  {
    id: 'checklist', title: 'Checklist', tap: /^row-/,
    brief: `A checklist the person ticks. Input: items, a list of { id, text }. Which items are ticked is the model's own memory: all start unticked, and an item that leaves the list and comes back is still ticked if it was.
Item i (from 0):
- row-<id>: a rect at (20, 20 + 36 i), 300 × 30, filled '@good' when ticked, else '@surface'. Pressing it (a drag that ends) ticks or unticks the item.
- text-<id>: a text with the item's text, with "✓ " before it when ticked.
- summary: a text such as "2 of 5 done", counting the items in the list.
Output done: the ids of the ticked items in the list, in the list's order.`,
    inputs: { items: [{ id: 'a', text: 'Solder' }, { id: 'b', text: 'Test' }, { id: 'c', text: 'Ship' }] },
    vary: { items: (r) => some(['a', 'b', 'c', 'd', 'e'])(r).map((id) => ({ id, text: 'Step ' + id + int(r, 1, 2) })) },
    contract: [[/^row-/, 'box fill'], [/^text-/, 'text'], [/^summary$/, 'text']],
    run: `defineModel({ state: () => ({ on: {} }), actions: { tap({ key, phase }, i, s) { if (phase === 'end') { const id = key.slice(4); s.on[id] = !s.on[id]; } } },
  run({ items }, ui, s) {
    const done = items.filter(x => s.on[x.id]).map(x => x.id);
    return { data: { done }, scene: [...items.flatMap((x, i) => [ui.rect({ key: 'row-' + x.id, x: 20, y: 20 + 36 * i, width: 300, height: 30, fill: s.on[x.id] ? '@good' : '@surface', drag: { action: 'tap' } }),
      ui.text({ key: 'text-' + x.id, x: 30, y: 40 + 36 * i, content: (s.on[x.id] ? '✓ ' : '') + x.text })]), ui.text({ key: 'summary', x: 340, y: 40, content: done.length + ' of ' + items.length + ' done' })] };
  } });`,
    live: `defineModel(({ items }, ui) => {
  const on = ui.state({}), done = ui.derived(() => items().filter(x => on()[x.id]).map(x => x.id));
  return { outputs: { done }, actions: { tap({ key, phase }) { const id = key.slice(4); if (phase === 'end') on.update(o => ({ ...o, [id]: !o[id] })); } },
    scene: [ui.each(items, x => x.id, (x, id, i) => [ui.rect({ key: 'row-' + id, x: 20, y: () => 20 + 36 * i(), width: 300, height: 30, fill: () => on()[id] ? '@good' : '@surface', drag: { action: 'tap' } }),
      ui.text({ key: 'text-' + id, x: 30, y: () => 40 + 36 * i(), content: () => (on()[id] ? '✓ ' : '') + x().text })]), ui.text({ key: 'summary', x: 340, y: 40, content: () => done().length + ' of ' + items().length + ' done' })] };
});`,
  },
  {
    id: 'waves', title: 'Sum of two waves',
    brief: `The sum of two sine waves, plotted. Inputs: a1, f1, a2, f2 (numbers, a1 and a2 above 0).
y(x) = a1 sin(2π f1 x) + a2 sin(2π f2 x), sampled at 201 evenly spaced x from 0 to 1.
- Draw it with ui.plot in the box [60, 40, 480, 240], x from 0 to 1 and y from −1.1 (a1 + a2) to 1.1 (a1 + a2). The curve's key is sum.
- peak-label: a text with the largest |y| of the samples to two decimals: "peak 1.23".
Output peak: that largest |y|.`,
    inputs: { a1: 1, f1: 3, a2: 0.5, f2: 7 },
    vary: { a1: real(0.2, 2), a2: real(0.2, 2), f1: real(1, 6), f2: real(1, 9) },
    contract: [[/^sum$/, 'box'], [/^peak-label$/, 'text']],
    lib: `const xs = Array.from({ length: 201 }, (_, i) => i / 200), wave = (a, f, b, g) => xs.map(x => a * Math.sin(2 * Math.PI * f * x) + b * Math.sin(2 * Math.PI * g * x)), top = ys => Math.max(...ys.map(Math.abs));\n`,
    run: `function run({ a1, f1, a2, f2 }, ui) {
  const ys = wave(a1, f1, a2, f2), m = 1.1 * (a1 + a2), p = ui.plot({ key: 'p', box: [60, 40, 480, 240], x: { domain: [0, 1] }, y: { domain: [-m, m] } });
  return { data: { peak: top(ys) }, scene: [...p.grid, p.curve('sum', xs, ys, { stroke: '@series-1' }), ui.text({ key: 'peak-label', x: 60, y: 20, content: 'peak ' + top(ys).toFixed(2) })] };
}`,
    live: `defineModel(({ a1, f1, a2, f2 }, ui) => {
  const ys = ui.derived(() => wave(a1(), f1(), a2(), f2())), peak = ui.derived(() => top(ys())), m = () => 1.1 * (a1() + a2());
  const p = ui.plot({ key: 'p', box: [60, 40, 480, 240], x: { domain: [0, 1] }, y: { domain: () => [-m(), m()] } });
  return { outputs: { peak }, scene: [p.grid, p.curve('sum', xs, ys, { stroke: '@series-1' }), ui.text({ key: 'peak-label', x: 60, y: 20, content: () => 'peak ' + peak().toFixed(2) })] };
});`,
  },
  {
    id: 'histogram', title: 'Histogram',
    brief: `A histogram of values from 0 to 100. Inputs: values (a list of numbers) and bins (a whole number, 1 or more).
The range is cut into that many equal bins. 100 belongs to the last bin; values below 0 or above 100 are left out.
- bin-<i>, i from 0: a rect w = 400 / bins wide at x = 40 + i w, its bottom edge at y = 240, its height 200 × its count / the largest count (0 when everything is 0). Every bin has one, empty or not.
Outputs: counts (a list), and mode, the index of the first fullest bin (null when no value counts).`,
    inputs: { values: [5, 12, 18, 40, 44, 47, 80, 100], bins: 5 },
    vary: { values: (r) => Array.from({ length: int(r, 0, 30) }, () => (r() < 0.1 ? 100 : Math.round(r() * 115 - 5))), bins: (r) => int(r, 1, 12) },
    contract: [[/^bin-/, 'box']],
    lib: `function count(values, bins) { const c = Array(bins).fill(0); for (const v of values) if (v >= 0 && v <= 100) c[Math.min(bins - 1, Math.floor(v / 100 * bins))]++; return c; }\n`,
    run: `function run({ values, bins }, ui) {
  const counts = count(values, bins), most = Math.max(...counts), w = 400 / bins;
  return { data: { counts, mode: most ? counts.indexOf(most) : null }, scene: counts.map((c, i) => { const h = most ? 200 * c / most : 0; return ui.rect({ key: 'bin-' + i, x: 40 + i * w, y: 240 - h, width: w, height: h, fill: '@series-1' }); }) };
}`,
    live: `defineModel(({ values, bins }, ui) => {
  const counts = ui.derived(() => count(values(), Math.max(1, bins()))), most = ui.derived(() => Math.max(...counts())), w = () => 400 / bins();
  return { outputs: { counts, mode: () => most() ? counts().indexOf(most()) : null }, scene: ui.each(counts, (_, i) => i, (c, key) => { const h = () => most() ? 200 * c() / most() : 0; return ui.rect({ key: 'bin-' + key, x: () => 40 + key * w(), y: () => 240 - h(), width: w, height: h, fill: '@series-1' }); }) };
});`,
  },
  {
    id: 'bezier', title: 'Bézier editor', drag: /^p\d$/,
    brief: `An editor for one cubic Bézier curve. Input: ov, an overrides record that holds where the person dragged each control point, { p0: { x, y }, … }. Without an entry the points are p0 (60, 200), p1 (120, 60), p2 (280, 60), p3 (340, 200).
- p0, p1, p2, p3: circles of radius 8 at the control points. Each can be dragged in both directions with a native drag that writes its own x and y in ov.
- arm-0: a line from p0 to p1. arm-1: a line from p2 to p3.
- curve: a polyline through 101 points of the curve, at t = 0, 0.01, … 1, with no fill.
Output length: the length of that polyline.`,
    inputs: { ov: {} },
    vary: { ov: (r) => Object.fromEntries(some(['p0', 'p1', 'p2', 'p3'])(r).map((k) => [k, { x: r() * 400, y: r() * 260 }])) },
    contract: [[/^p\d$/, 'box'], [/^arm-/, 'ends'], [/^curve$/, 'box']],
    lib: `const REST = { p0: [60, 200], p1: [120, 60], p2: [280, 60], p3: [340, 200] }, KEYS = Object.keys(REST);
const place = (ov, k) => [ov[k]?.x ?? REST[k][0], ov[k]?.y ?? REST[k][1]];
const trace = ps => Array.from({ length: 101 }, (_, i) => { const t = i / 100, u = 1 - t, w = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; return [0, 1].map(a => ps.reduce((s, p, k) => s + w[k] * p[a], 0)); });
const long = c => c.slice(1).reduce((s, p, i) => s + Math.hypot(p[0] - c[i][0], p[1] - c[i][1]), 0);\n`,
    run: `function run({ ov }, ui) {
  const ps = KEYS.map(k => place(ov, k)), c = trace(ps), arm = (key, a, b) => ui.line({ key, x1: a[0], y1: a[1], x2: b[0], y2: b[1], stroke: '@grid' });
  return { data: { length: long(c) }, scene: [arm('arm-0', ps[0], ps[1]), arm('arm-1', ps[2], ps[3]), ui.polyline({ key: 'curve', points: c, fill: 'none', stroke: '@accent' }),
    ...KEYS.map((k, i) => ui.circle({ key: k, cx: ps[i][0], cy: ps[i][1], r: 8, drag: { axis: 'xy', drives: { x: ui.override('ov', k, 'x'), y: ui.override('ov', k, 'y') } } }))] };
}`,
    live: `defineModel(({ ov }, ui) => {
  const ps = ui.derived(() => KEYS.map(k => place(ov(), k))), c = ui.derived(() => trace(ps())), arm = (key, a, b) => ui.line({ key, x1: () => ps()[a][0], y1: () => ps()[a][1], x2: () => ps()[b][0], y2: () => ps()[b][1], stroke: '@grid' });
  return { outputs: { length: () => long(c()) }, scene: [arm('arm-0', 0, 1), arm('arm-1', 2, 3), ui.polyline({ key: 'curve', points: c, fill: 'none', stroke: '@accent' }),
    KEYS.map((k, i) => ui.circle({ key: k, cx: () => ps()[i][0], cy: () => ps()[i][1], r: 8, drag: { axis: 'xy', drives: { x: ui.override('ov', k, 'x'), y: ui.override('ov', k, 'y') } } }))] };
});`,
  },
  {
    id: 'legend', title: 'Legend that singles out a series', tap: /^chip-[a-z]$/,
    brief: `A legend that singles out one series. Input: series, a list of { id, name, color }. Which one is selected is the model's own memory: none at first. While the selected series is not in the list, nothing counts as selected; if it comes back it is selected again.
Series i (from 0):
- chip-<id>: a rect at (20 + 110 i, 20), 100 × 28, its stroke '@accent' when selected, else '@grid'. Pressing it (a drag that ends) selects the series, or unselects it if it was the selected one.
- chip-<id>-label: a text with the name.
- line-<id>: a line from (20, 80 + 20 i) to (340, 80 + 20 i), its stroke the series' color, its opacity 1 when it is selected or nothing is, else 0.2.
Output selected: the selected id, or null.`,
    inputs: { series: [{ id: 'a', name: 'North', color: '@series-1' }, { id: 'b', name: 'South', color: '@series-2' }, { id: 'c', name: 'East', color: '@series-3' }] },
    vary: { series: (r) => some(['a', 'b', 'c', 'd'], 1)(r).map((id) => ({ id, name: 'Area ' + id, color: one(...colours)(r) })) },
    contract: [[/^chip-[a-z]$/, 'box stroke'], [/^chip-.-label$/, 'text'], [/^line-/, 'ends stroke']],
    run: `defineModel({ state: () => ({ id: null }), actions: { pick({ key, phase }, i, s) { const id = key.slice(5); if (phase === 'end') s.id = s.id === id ? null : id; } },
  run({ series }, ui, s) {
    const on = series.some(x => x.id === s.id) ? s.id : null;
    return { data: { selected: on }, scene: series.flatMap((x, i) => [ui.rect({ key: 'chip-' + x.id, x: 20 + 110 * i, y: 20, width: 100, height: 28, fill: '@surface', stroke: x.id === on ? '@accent' : '@grid', drag: { action: 'pick' } }), ui.text({ key: 'chip-' + x.id + '-label', x: 30 + 110 * i, y: 38, content: x.name, inert: true }),
      ui.line({ key: 'line-' + x.id, x1: 20, y1: 80 + 20 * i, x2: 340, y2: 80 + 20 * i, stroke: x.color, opacity: on === null || on === x.id ? 1 : 0.2 })]) };
  } });`,
    live: `defineModel(({ series }, ui) => {
  const picked = ui.state(null), on = ui.derived(() => series().some(x => x.id === picked()) ? picked() : null);
  return { outputs: { selected: on }, actions: { pick({ key, phase }) { const id = key.slice(5); if (phase === 'end') picked.set(picked() === id ? null : id); } },
    scene: ui.each(series, x => x.id, (x, id, i) => [ui.rect({ key: 'chip-' + id, x: () => 20 + 110 * i(), y: 20, width: 100, height: 28, fill: '@surface', stroke: () => id === on() ? '@accent' : '@grid', drag: { action: 'pick' } }), ui.text({ key: 'chip-' + id + '-label', x: () => 30 + 110 * i(), y: 38, content: () => x().name, inert: true }),
      ui.line({ key: 'line-' + id, x1: 20, y1: () => 80 + 20 * i(), x2: 340, y2: () => 80 + 20 * i(), stroke: () => x().color, opacity: () => on() === null || on() === id ? 1 : 0.2 })]) };
});`,
  },
  {
    id: 'life', title: 'Game of life', clock: true, press: ['clear'], drag: /^cells$/, noCancel: true,
    brief: `Conway's game of life on 24 columns × 16 rows, its edges joined left to right and top to bottom. Input: running.
It starts with five live cells, (column, row): (1, 0), (2, 1), (0, 2), (1, 2), (2, 2). Each clock step is one generation, however long the step is.
- cells: a raster at (20, 20), 240 × 160 px, 24 × 16 cells, value 1 alive and 0 dead, row by row.
The person draws on it with a stroke (drag action): each point given with phase 'move' makes the cell under it alive (points outside do nothing). The end of a stroke adds nothing.
Action clear: every cell dead, generation back to 0. Outputs: alive (how many) and generation (how many steps since the start or the last clear).`,
    inputs: { running: true }, vary: { running: flip('running') },
    contract: [[/^cells$/, 'box values']],
    lib: `const W = 24, H = 16, first = () => { const g = new Uint8Array(W * H); for (const [x, y] of [[1, 0], [2, 1], [0, 2], [1, 2], [2, 2]]) g[y * W + x] = 1; return g; };
const next = g => g.map((v, i) => { const x = i % W, y = (i - x) / W; let n = 0; for (let b = -1; b < 2; b++) for (let a = -1; a < 2; a++) if (a || b) n += g[((y + b + H) % H) * W + (x + a + W) % W]; return n === 3 || (v && n === 2) ? 1 : 0; });
const draw = (g, points) => { for (const [px, py] of points) { const x = Math.floor((px - 20) / 10), y = Math.floor((py - 20) / 10); if (x >= 0 && x < W && y >= 0 && y < H) g[y * W + x] = 1; } };\n`,
    run: `defineModel({ state: () => ({ g: first(), n: 0, t: null }), actions: { clear(a, i, s) { s.g.fill(0); s.n = 0; }, draw({ phase, points }, i, s) { if (phase === 'move') draw(s.g, points); } },
  run({ t }, ui, s) {
    if (s.t !== null && t !== s.t) { s.g = next(s.g); s.n++; } s.t = t;
    return { data: { alive: s.g.reduce((a, b) => a + b, 0), generation: s.n }, scene: [ui.raster({ key: 'cells', x: 20, y: 20, width: 240, height: 160, cols: W, rows: H, values: s.g, drag: { action: 'draw' } })] };
  } });`,
    live: `defineModel(({ running }, ui) => {
  const g = ui.buffer(first()), n = ui.state(0);
  ui.tick(() => { g.edit(a => a.set(next(a))); n.update(k => k + 1); }, { while: running });
  return { outputs: { alive: () => g().reduce((a, b) => a + b, 0), generation: n }, actions: { clear() { g.edit(a => a.fill(0)); n.set(0); }, draw({ phase, points }) { if (phase === 'move') g.edit(a => draw(a, points)); } },
    scene: [ui.raster({ key: 'cells', x: 20, y: 20, width: 240, height: 160, cols: W, rows: H, values: g, drag: { action: 'draw' } })] };
});`,
  },
  {
    id: 'gantt', title: 'Schedule with a critical path',
    brief: `A schedule. Input: jobs, a list of { id, name, days, after }, where after lists the ids that must finish first (never in a circle; a job may come before one it waits for in the list).
Each job starts as soon as all it waits for have finished, or at day 0. The schedule ends when the last job does. A job is critical when a day's delay to it would delay the end.
Job i (from 0), in the list's order:
- bar-<id>: a rect at x = 100 + 24 × its start day, y = 40 + 30 i, 24 px wide per day, 22 high, filled '@warn' when critical, else '@series-1'.
- name-<id>: a text with the name.
Outputs: total (days to the end) and critical (the ids of critical jobs, in the list's order).`,
    inputs: { jobs: [{ id: 'a', name: 'Design', days: 3, after: [] }, { id: 'b', name: 'Build', days: 5, after: ['a'] }, { id: 'c', name: 'Docs', days: 2, after: ['a'] }, { id: 'd', name: 'Ship', days: 1, after: ['b', 'c'] }] },
    vary: { jobs: (r) => { const ids = ['a', 'b', 'c', 'd', 'e', 'f'].slice(0, int(r, 1, 6)), order = some(ids, ids.length)(r); return order.map((id) => ({ id, name: 'Job ' + id, days: int(r, 1, 6), after: ids.filter((x) => x < id && r() < 0.4) })); } },
    contract: [[/^bar-/, 'box fill'], [/^name-/, 'text']],
    lib: `function plan(jobs) {
  const by = Object.fromEntries(jobs.map(j => [j.id, j])), end = {}, tail = {};
  const ends = id => end[id] ??= by[id].days + Math.max(0, ...by[id].after.map(ends));
  const after = id => tail[id] ??= Math.max(0, ...jobs.filter(j => j.after.includes(id)).map(j => j.days + after(j.id)));
  const total = Math.max(0, ...jobs.map(j => ends(j.id)));
  return { total, rows: jobs.map(j => ({ ...j, start: ends(j.id) - j.days, critical: ends(j.id) + after(j.id) === total })) };
}\n`,
    run: `function run({ jobs }, ui) {
  const { total, rows } = plan(jobs);
  return { data: { total, critical: rows.filter(j => j.critical).map(j => j.id) }, scene: rows.flatMap((j, i) => [ui.rect({ key: 'bar-' + j.id, x: 100 + 24 * j.start, y: 40 + 30 * i, width: 24 * j.days, height: 22, fill: j.critical ? '@warn' : '@series-1' }), ui.text({ key: 'name-' + j.id, x: 20, y: 55 + 30 * i, content: j.name })]) };
}`,
    live: `defineModel(({ jobs }, ui) => {
  const p = ui.derived(() => plan(jobs()));
  return { outputs: { total: () => p().total, critical: () => p().rows.filter(j => j.critical).map(j => j.id) }, scene: ui.each(() => p().rows, j => j.id, (j, id, i) => [ui.rect({ key: 'bar-' + id, x: () => 100 + 24 * j().start, y: () => 40 + 30 * i(), width: () => 24 * j().days, height: 22, fill: () => j().critical ? '@warn' : '@series-1' }), ui.text({ key: 'name-' + id, x: 20, y: () => 55 + 30 * i(), content: () => j().name })]) };
});`,
  },
  {
    id: 'tree', title: 'Binary search tree',
    brief: `A drawing of a binary search tree. Input: values, a list of whole numbers, put into an empty tree one after another (smaller to the left, larger to the right, one already there is left out). There is no balancing.
A value's rank is its place, from 0, among all values in the tree from smallest to largest; its depth is 0 for the root.
- node-<value>: a circle of radius 14 at (40 + 40 × rank, 40 + 60 × depth). label-<value>: a text with the value.
- edge-<value>, for every value but the root's: a line from its parent's centre to its own.
Outputs: levels (0 for an empty tree, 1 for a root alone) and count.`,
    inputs: { values: [8, 3, 10, 1, 6, 14] }, vary: { values: (r) => Array.from({ length: int(r, 0, 9) }, () => int(r, 1, 20)) },
    contract: [[/^node-/, 'box'], [/^label-/, 'text'], [/^edge-/, 'ends']],
    lib: `function tree(values) {
  const nodes = [];
  for (const v of values) { let p = null, n = nodes[0]; while (n && n.v !== v) { p = n; n = v < n.v ? n.l : n.r; } if (n) continue; n = { v, p, depth: p ? p.depth + 1 : 0 }; if (p) p[v < p.v ? 'l' : 'r'] = n; nodes.push(n); }
  [...nodes].sort((a, b) => a.v - b.v).forEach((n, i) => { n.x = 40 + 40 * i; n.y = 40 + 60 * n.depth; });
  return nodes;
}\n`,
    run: `function run({ values }, ui) {
  const ns = tree(values);
  return { data: { levels: Math.max(0, ...ns.map(n => n.depth + 1)), count: ns.length }, scene: [...ns.filter(n => n.p).map(n => ui.line({ key: 'edge-' + n.v, x1: n.p.x, y1: n.p.y, x2: n.x, y2: n.y, stroke: '@axis' })), ...ns.flatMap(n => [ui.circle({ key: 'node-' + n.v, cx: n.x, cy: n.y, r: 14, fill: '@surface' }), ui.text({ key: 'label-' + n.v, x: n.x, y: n.y, content: String(n.v) })])] };
}`,
    live: `defineModel(({ values }, ui) => {
  const ns = ui.derived(() => tree(values()));
  return { outputs: { levels: () => Math.max(0, ...ns().map(n => n.depth + 1)), count: () => ns().length }, scene: [ui.each(() => ns().filter(n => n.p), n => n.v, (n, v) => ui.line({ key: 'edge-' + v, x1: () => n().p.x, y1: () => n().p.y, x2: () => n().x, y2: () => n().y, stroke: '@axis' })),
    ui.each(ns, n => n.v, (n, v) => [ui.circle({ key: 'node-' + v, cx: () => n().x, cy: () => n().y, r: 14, fill: '@surface' }), ui.text({ key: 'label-' + v, x: () => n().x, y: () => n().y, content: v })])] };
});`,
  },
  {
    id: 'pendulum', title: 'Pendulum you can hold', clock: true, press: ['reset'], drag: /^bob$/,
    brief: `A pendulum. Inputs: length (metres), damping, running. Its angle a (radians, 0 hanging straight down, positive to the right) starts at 0.6, its speed w at 0.
Each step of dt seconds, in this order: w += (−9.81 / length × sin a − damping × w) × dt, then a += w × dt.
It hangs from (200, 60), 100 px to a metre.
- rod: a line from there to the bob. bob: a circle of radius 14.
The person can drag the bob (a stroke): on every 'move' the pendulum points from its hanging point to the pointer, with w = 0. While the bob is held, the clock does not move it. On 'end' it is let go from there. On 'cancel' it goes back to the angle and speed it had when the stroke began.
Action reset: back to the start. Outputs: angle, and energy = 0.5 × length² × w² + 9.81 × length × (1 − cos a).`,
    inputs: { length: 1.2, damping: 0.1, running: true },
    vary: { length: real(0.5, 2), damping: real(0, 0.6), running: flip('running') },
    contract: [[/^rod$/, 'ends'], [/^bob$/, 'box']],
    lib: `const START = { a: 0.6, w: 0 }, step = (s, L, d, dt) => { const w = s.w + (-9.81 / L * Math.sin(s.a) - d * s.w) * dt; return { a: s.a + w * dt, w }; };
const energy = (s, L) => 0.5 * L * L * s.w * s.w + 9.81 * L * (1 - Math.cos(s.a)), spot = (s, L) => [200 + 100 * L * Math.sin(s.a), 60 + 100 * L * Math.cos(s.a)];\n`,
    run: `defineModel({ state: () => ({ s: START, before: null, t: null }), actions: { reset(a, i, m) { m.s = START; },
    hold({ phase, current: [x, y] }, i, m) { if (phase === 'cancel') { if (m.before) m.s = m.before; m.before = null; return; } m.before ??= m.s; m.s = { a: Math.atan2(x - 200, y - 60), w: 0 }; if (phase === 'end') m.before = null; } },
  run({ length: L, damping, t }, ui, m) {
    if (m.t !== null && t !== m.t && !m.before) m.s = step(m.s, L, damping, t - m.t); m.t = t;
    const [x, y] = spot(m.s, L);
    return { data: { angle: m.s.a, energy: energy(m.s, L) }, scene: [ui.line({ key: 'rod', x1: 200, y1: 60, x2: x, y2: y, stroke: '@ink' }), ui.circle({ key: 'bob', cx: x, cy: y, r: 14, drag: { action: 'hold' } })] };
  } });`,
    live: `defineModel(({ length: L, damping, running }, ui) => {
  const s = ui.state(START), before = ui.state(null), at = ui.derived(() => spot(s(), L()));
  ui.tick(dt => { if (!before()) s.set(step(s(), L(), damping(), dt)); }, { while: running });
  return { outputs: { angle: () => s().a, energy: () => energy(s(), L()) }, actions: { reset() { s.set(START); },
      hold({ phase, current: [x, y] }) { if (phase === 'cancel') { if (before()) s.set(before()); before.set(null); return; } if (!before()) before.set(s()); s.set({ a: Math.atan2(x - 200, y - 60), w: 0 }); if (phase === 'end') before.set(null); } },
    scene: [ui.line({ key: 'rod', x1: 200, y1: 60, x2: () => at()[0], y2: () => at()[1], stroke: '@ink' }), ui.circle({ key: 'bob', cx: () => at()[0], cy: () => at()[1], r: 14, drag: { action: 'hold' } })] };
});`,
  },
  {
    id: 'stopwatch', title: 'Stopwatch with laps', clock: true, press: ['lap', 'reset', 'lap'],
    brief: `A stopwatch. Input: running. It counts the clock's time while running.
- time: a text with the seconds counted to one decimal: "12.3 s".
- lap-<k> for lap k (1, 2, 3 …), the newest on top: a text at y = 100 + 24 × (how many laps are newer), such as "Lap 2: 3.4 s", its time being the time since the lap before it (or since 0), to one decimal.
Action lap: ends a lap now. Action reset: time 0 and no laps.
Outputs: elapsed, and best: the shortest lap's time (null without laps).`,
    inputs: { running: true }, vary: { running: flip('running') },
    contract: [[/^time$/, 'text'], [/^lap-/, 'text y']],
    lib: `const at = (key, y, content) => ({ key, x: 20, y, content });\n`,
    run: `defineModel({ state: () => ({ e: 0, laps: [], t: null }), actions: { lap(a, i, s) { s.laps.push(s.e - s.laps.reduce((x, y) => x + y, 0)); }, reset(a, i, s) { s.e = 0; s.laps = []; } },
  run({ t }, ui, s) {
    if (s.t !== null) s.e += t - s.t; s.t = t;
    return { data: { elapsed: s.e, best: s.laps.length ? Math.min(...s.laps) : null }, scene: [ui.text(at('time', 60, s.e.toFixed(1) + ' s')), ...s.laps.map((l, i) => ui.text(at('lap-' + (i + 1), 100 + 24 * (s.laps.length - 1 - i), 'Lap ' + (i + 1) + ': ' + l.toFixed(1) + ' s')))] };
  } });`,
    live: `defineModel(({ running }, ui) => {
  const e = ui.state(0), laps = ui.state([]);
  ui.tick(dt => e.update(x => x + dt), { while: running });
  return { outputs: { elapsed: e, best: () => laps().length ? Math.min(...laps()) : null }, actions: { lap() { laps.update(l => [...l, e() - l.reduce((x, y) => x + y, 0)]); }, reset() { e.set(0); laps.set([]); } },
    scene: [ui.text(at('time', 60, () => e().toFixed(1) + ' s')), ui.each(laps, (_, i) => i + 1, (l, k) => ui.text(at('lap-' + k, () => 100 + 24 * (laps().length - k), () => 'Lap ' + k + ': ' + l().toFixed(1) + ' s')))] };
});`,
  },
  {
    id: 'range', title: 'Range slider', drag: /^knob-/,
    brief: `A slider with two knobs for a range from 0 to 100. Inputs: lo and hi (whole numbers, hi at least 5 above lo).
Value v is at x = 40 + 4 v, on a track at y = 60.
- knob-lo and knob-hi: circles of radius 10 at the two values. span: a rect between them, from y = 57 to y = 63.
- label: a text such as "20 – 60" (with an en dash).
Dragging a knob (a stroke) gives its input the value under the pointer, rounded to a whole number, kept from 0 to 100 and at least 5 from the other knob's. The picture and the output follow during the drag; letting go sets the input; a cancelled drag changes nothing.
Output width: hi − lo.`,
    inputs: { lo: 20, hi: 60 }, vary: { lo: (r, n) => int(r, 0, n.hi - 5), hi: (r, n) => int(r, n.lo + 5, 100) },
    contract: [[/^knob-/, 'box'], [/^span$/, 'box'], [/^label$/, 'text']],
    lib: `const X = v => 40 + 4 * v, moved = (key, x, lo, hi) => { const v = Math.round((x - 40) / 4); return key === 'knob-lo' ? { lo: Math.max(0, Math.min(hi - 5, v)) } : { hi: Math.min(100, Math.max(lo + 5, v)) }; };\n`,
    run: `defineModel({ actions: { slide({ key, phase, current }, { lo, hi }) { if (phase !== 'cancel') return { set: moved(key, current[0], lo, hi) }; } },
  run({ lo, hi }, ui) {
    const knob = (key, v) => ui.circle({ key, cx: X(v), cy: 60, r: 10, drag: { action: 'slide' } });
    return { data: { width: hi - lo }, scene: [ui.rect({ key: 'span', x: X(lo), y: 57, width: 4 * (hi - lo), height: 6, fill: '@accent' }), knob('knob-lo', lo), knob('knob-hi', hi), ui.text({ key: 'label', x: 40, y: 100, content: lo + ' – ' + hi })] };
  } });`,
    live: `defineModel(({ lo, hi }, ui) => {
  const knob = (key, v) => ui.circle({ key, cx: () => X(v()), cy: 60, r: 10, drag: { action: 'slide' } });
  return { outputs: { width: () => hi() - lo() }, actions: { slide({ key, phase, current }) { if (phase !== 'cancel') return { set: moved(key, current[0], lo(), hi()) }; } },
    scene: [ui.rect({ key: 'span', x: () => X(lo()), y: 57, width: () => 4 * (hi() - lo()), height: 6, fill: '@accent' }), knob('knob-lo', lo), knob('knob-hi', hi), ui.text({ key: 'label', x: 40, y: 100, content: () => lo() + ' – ' + hi() })] };
});`,
  },
  {
    id: 'heatmap', title: 'Heatmap with its peak',
    brief: `A heatmap that marks its peak. Inputs: cols and rows (whole numbers), kx and ky.
Cell (i, j), column i and row j from 0, has the value sin(2π kx (i + 0.5) / cols) × cos(2π ky (j + 0.5) / rows) + 0.1 i / cols + 0.037 j / rows.
- field: a raster of these at (20, 20), 400 × 300 px.
- peak: a circle of radius 6 at the centre of the cell with the largest value. peak-label: a text with that value to three decimals.
Output peak: { col, row, value }.`,
    inputs: { cols: 24, rows: 16, kx: 1.3, ky: 0.8 },
    vary: { cols: (r) => int(r, 4, 40), rows: (r) => int(r, 4, 30), kx: real(0.3, 3), ky: real(0.3, 3) },
    contract: [[/^field$/, 'box values'], [/^peak$/, 'box'], [/^peak-label$/, 'text']],
    lib: `const field = (n, m, kx, ky) => Float32Array.from({ length: n * m }, (_, k) => { const i = k % n, j = (k - i) / n; return Math.sin(2 * Math.PI * kx * (i + 0.5) / n) * Math.cos(2 * Math.PI * ky * (j + 0.5) / m) + 0.1 * i / n + 0.037 * j / m; });
const best = (v, n) => { let k = 0; v.forEach((x, i) => { if (x > v[k]) k = i; }); return { col: k % n, row: Math.floor(k / n), value: v[k] }; };\n`,
    run: `function run({ cols, rows, kx, ky }, ui) {
  const values = field(cols, rows, kx, ky), p = best(values, cols);
  return { data: { peak: p }, scene: [ui.raster({ key: 'field', x: 20, y: 20, width: 400, height: 300, cols, rows, values }), ui.circle({ key: 'peak', cx: 20 + 400 * (p.col + 0.5) / cols, cy: 20 + 300 * (p.row + 0.5) / rows, r: 6, fill: 'none', stroke: '@ink' }), ui.text({ key: 'peak-label', x: 20, y: 340, content: p.value.toFixed(3) })] };
}`,
    live: `defineModel(({ cols, rows, kx, ky }, ui) => {
  const values = ui.derived(() => field(cols(), rows(), kx(), ky())), p = ui.derived(() => best(values(), cols()));
  return { outputs: { peak: p }, scene: [ui.raster({ key: 'field', x: 20, y: 20, width: 400, height: 300, cols, rows, values }), ui.circle({ key: 'peak', cx: () => 20 + 400 * (p().col + 0.5) / cols(), cy: () => 20 + 300 * (p().row + 0.5) / rows(), r: 6, fill: 'none', stroke: '@ink' }), ui.text({ key: 'peak-label', x: 20, y: 340, content: () => p().value.toFixed(3) })] };
});`,
  },
  {
    id: 'gears', title: 'Two meshing gears',
    brief: `Two gears that turn together. Inputs: teeth1, teeth2 (whole numbers) and angle, how far the first has turned (radians, clockwise on screen, where y grows downward).
A gear's radius is 4 px for each tooth. The first is centred at (200, 200), the second to its right, just touching.
- gear-1, gear-2: circles. mark-1: a line from the first centre to its rim, pointing right when angle is 0. mark-2: the same on the second, pointing left when angle is 0. The gears roll on each other without slipping, so the second turns the other way.
- ratio: a text with teeth1 / teeth2 to two decimals.
Output angle2: how far the second has turned, negative for anticlockwise.`,
    inputs: { teeth1: 20, teeth2: 12, angle: 0.4 },
    vary: { teeth1: (r) => int(r, 8, 30), teeth2: (r) => int(r, 8, 30), angle: real(-4, 4) },
    contract: [[/^gear-/, 'box'], [/^mark-/, 'ends'], [/^ratio$/, 'text']],
    run: `function run({ teeth1, teeth2, angle }, ui) {
  const a2 = -angle * teeth1 / teeth2, x2 = 200 + 4 * (teeth1 + teeth2), gear = (k, x, n, a) => [ui.circle({ key: 'gear-' + k, cx: x, cy: 200, r: 4 * n, fill: '@surface', stroke: '@ink' }), ui.line({ key: 'mark-' + k, x1: x, y1: 200, x2: x + 4 * n * Math.cos(a), y2: 200 + 4 * n * Math.sin(a), stroke: '@accent' })];
  return { data: { angle2: a2 }, scene: [...gear(1, 200, teeth1, angle), ...gear(2, x2, teeth2, Math.PI + a2), ui.text({ key: 'ratio', x: 200, y: 380, content: (teeth1 / teeth2).toFixed(2) })] };
}`,
    live: `defineModel(({ teeth1, teeth2, angle }, ui) => {
  const a2 = () => -angle() * teeth1() / teeth2(), gear = (k, x, n, a) => [ui.circle({ key: 'gear-' + k, cx: x, cy: 200, r: () => 4 * n(), fill: '@surface', stroke: '@ink' }), ui.line({ key: 'mark-' + k, x1: x, y1: 200, x2: () => x() + 4 * n() * Math.cos(a()), y2: () => 200 + 4 * n() * Math.sin(a()), stroke: '@accent' })];
  return { outputs: { angle2: a2 }, scene: [gear(1, () => 200, teeth1, angle), gear(2, () => 200 + 4 * (teeth1() + teeth2()), teeth2, () => Math.PI + a2()), ui.text({ key: 'ratio', x: 200, y: 380, content: () => (teeth1() / teeth2()).toFixed(2) })] };
});`,
  },
  {
    id: 'tower', title: 'Twisted tower (3D)',
    brief: `A 3D tower of floors. Inputs: floors (a whole number), twist (degrees between one floor and the next), taper (0 to 0.8) and pick (the index of a floor, or −1).
Floor i, from 0 at the bottom:
- floor-<i>: a mesh3d box at (0, i + 0.5, 0), turned i × twist degrees about the vertical (y) axis, scaled to s × 0.9 × s with s = 4 × (1 − taper × i / floors). Its color is '@accent' for the picked floor, else '@series-2'.
Output top: s of the highest floor (0 without floors).`,
    inputs: { floors: 8, twist: 6, taper: 0.4, pick: 2 },
    vary: { floors: (r) => int(r, 0, 12), twist: real(-20, 20), taper: real(0, 0.8), pick: (r) => int(r, -1, 11) },
    contract: [[/^floor-/, 'pos rot scale fill']],
    run: `function run({ floors, twist, taper, pick }, ui) {
  const s = i => 4 * (1 - taper * i / floors);
  return { data: { top: floors > 0 ? s(floors - 1) : 0 }, scene: Array.from({ length: Math.max(0, floors) }, (_, i) => ui.mesh3d({ key: 'floor-' + i, shape: 'box', pos: [0, i + 0.5, 0], rot: [0, i * twist * Math.PI / 180, 0], scale: [s(i), 0.9, s(i)], color: i === pick ? '@accent' : '@series-2' })) };
}`,
    live: `defineModel(({ floors, twist, taper, pick }, ui) => {
  const s = i => 4 * (1 - taper() * i / floors());
  return { outputs: { top: () => floors() > 0 ? s(floors() - 1) : 0 }, scene: ui.each(() => Array.from({ length: Math.max(0, floors()) }, (_, i) => i), i => i, (_, key) => { const i = +key; return ui.mesh3d({ key: 'floor-' + i, shape: 'box', pos: [0, i + 0.5, 0], rot: () => [0, i * twist() * Math.PI / 180, 0], scale: () => [s(i), 0.9, s(i)], color: () => i === pick() ? '@accent' : '@series-2' }); }) };
});`,
  },
  {
    id: 'vase', title: 'Turned vase (3D)',
    brief: `A vase turned from a profile. Inputs: radii, a list of 2 or more radii from the foot to the rim, evenly spaced, and height.
- vase: a mesh3d with ui.lathe's geometry (32 segments) for the profile [x, radius] with x from 0 to height, at (0, 0, 0), turned 90° about z so that it stands up: rot [0, 0, π / 2].
- rim: a mesh3d torus at (0, height, 0), scaled to twice the last radius in all three directions.
Output volume: that of the stack of cone slices, each π h / 3 × (a² + a b + b²) for slice height h and end radii a and b.`,
    inputs: { radii: [1, 1.6, 0.8, 1.2], height: 4 },
    vary: { radii: (r) => Array.from({ length: int(r, 2, 7) }, () => 0.3 + r() * 2), height: real(2, 6) },
    contract: [[/^vase$/, 'mesh pos rot'], [/^rim$/, 'pos scale']],
    lib: `const profile = (radii, h) => radii.map((r, i) => [h * i / (radii.length - 1), r]), volume = (radii, h) => radii.slice(1).reduce((s, b, i) => s + Math.PI * h / (radii.length - 1) / 3 * (radii[i] ** 2 + radii[i] * b + b * b), 0);\n`,
    run: `function run({ radii, height }, ui) {
  const r = 2 * radii[radii.length - 1];
  return { data: { volume: volume(radii, height) }, scene: [ui.mesh3d({ key: 'vase', shape: 'indexed', pos: [0, 0, 0], rot: [0, 0, Math.PI / 2], geometry: ui.lathe({ profile: profile(radii, height), segments: 32 }) }), ui.mesh3d({ key: 'rim', shape: 'torus', pos: [0, height, 0], scale: [r, r, r] })] };
}`,
    live: `defineModel(({ radii, height }, ui) => ({ outputs: { volume: () => volume(radii(), height()) }, scene: [
  ui.mesh3d({ key: 'vase', shape: 'indexed', pos: [0, 0, 0], rot: [0, 0, Math.PI / 2], geometry: ui.lathe({ profile: () => profile(radii(), height()), segments: 32 }) }),
  ui.mesh3d({ key: 'rim', shape: 'torus', pos: [0, height, 0], scale: () => { const r = 2 * radii()[radii().length - 1]; return [r, r, r]; } })] }));`,
  },
  {
    id: 'ellipsis', title: 'Names that fit',
    brief: `Names shortened to fit. Inputs: names (a list of texts) and width (px).
Name i, from 0, is set at font size 14. If it is wider than width by ui.measure, it is cut to the longest beginning that fits with "…" added after it (just "…" if none does).
- box-<i>: a rect at (20, 20 + 30 i), width × 24. name-<i>: a text with the name as shown.
Output cut: how many names were shortened.`,
    inputs: { names: ['Impedance controller', 'Fan', 'Thermocouple amplifier'], width: 100 },
    vary: { names: (r) => some(['Impedance controller', 'Fan', 'Thermocouple amplifier', 'Relay', 'Differential pair', 'Bus'])(r), width: real(24, 180) },
    contract: [[/^box-/, 'box'], [/^name-/, 'text']],
    lib: `const wide = (ui, t) => ui.measure(t, { fontSize: 14 }).width, fit = (ui, t, w) => { if (wide(ui, t) <= w) return t; let n = t.length; while (n > 0 && wide(ui, t.slice(0, n) + '…') > w) n--; return t.slice(0, n) + '…'; };\n`,
    run: `function run({ names, width }, ui) {
  const shown = names.map(t => fit(ui, t, width));
  return { data: { cut: shown.filter((t, i) => t !== names[i]).length }, scene: shown.flatMap((t, i) => [ui.rect({ key: 'box-' + i, x: 20, y: 20 + 30 * i, width, height: 24, fill: '@surface' }), ui.text({ key: 'name-' + i, x: 20, y: 37 + 30 * i, content: t, fontSize: 14 })]) };
}`,
    live: `defineModel(({ names, width }, ui) => {
  const shown = ui.derived(() => names().map(t => fit(ui, t, width())));
  return { outputs: { cut: () => shown().filter((t, i) => t !== names()[i]).length }, scene: ui.each(shown, (_, i) => i, (t, key) => [ui.rect({ key: 'box-' + key, x: 20, y: 20 + 30 * key, width, height: 24, fill: '@surface' }), ui.text({ key: 'name-' + key, x: 20, y: 37 + 30 * key, content: t, fontSize: 14 })]) };
});`,
  },
  {
    id: 'logplot', title: 'Linear or log plot',
    brief: `A plot whose vertical axis can be linear or logarithmic. Inputs: ys (a list of 2 or more positive numbers) and log (true or false).
Draw it with ui.plot({ key: 'p', … }) in the box [60, 40, 480, 240], and draw its grid. x goes from 0 to the last index. y goes from 0 to 1.1 × the largest value when linear; when log, on a log scale, from half the smallest to twice the largest.
- line: the plot's curve of ys against their index. last: the plot's point of the last value.
Output span: the y axis's [low, high].`,
    inputs: { ys: [1, 3, 9, 30, 70], log: false },
    vary: { ys: (r) => Array.from({ length: int(r, 2, 12) }, () => 10 ** (r() * 3 - 0.5)), log: flip('log') },
    contract: [[/^p-base$/, 'ends'], [/^line$/, 'box'], [/^last$/, 'centre']],
    lib: `const reach = (ys, log) => log ? [Math.min(...ys) / 2, Math.max(...ys) * 2] : [0, Math.max(...ys) * 1.1];\n`,
    run: `function run({ ys, log }, ui) {
  const xs = ys.map((_, i) => i), span = reach(ys, log), p = ui.plot({ key: 'p', box: [60, 40, 480, 240], x: { domain: [0, ys.length - 1] }, y: { domain: span, scale: log ? 'log' : 'linear' } });
  return { data: { span }, scene: [...p.grid, p.curve('line', xs, ys, { stroke: '@series-1' }), p.point('last', ys.length - 1, ys[ys.length - 1])] };
}`,
    live: `defineModel(({ ys, log }, ui) => {
  const span = ui.derived(() => reach(ys(), log())), end = () => ys().length - 1, p = ui.plot({ key: 'p', box: [60, 40, 480, 240], x: { domain: () => [0, end()] }, y: { domain: span, scale: () => log() ? 'log' : 'linear' } });
  return { outputs: { span }, scene: [p.grid, p.curve('line', () => ys().map((_, i) => i), ys, { stroke: '@series-1' }), p.point('last', end, () => ys()[end()])] };
});`,
  },
  {
    id: 'average', title: 'Moving average',
    brief: `A series and its moving average. Inputs: values (a list of 2 or more numbers from 0 to 100) and span (a whole number, 1 or more).
The average at index i is the mean of the span values ending at i; it exists only from the index where there are that many.
Index i is at x = 40 + 12 i, value v at y = 240 − 2 v.
- raw: a polyline through the values. smooth: a polyline through the averages, there only when there are 2 or more of them.
- note: a text with the last average to one decimal, or "too short" when there is none.
Outputs: average (the list of averages that exist) and last (the last of them, or null).`,
    inputs: { values: [10, 30, 20, 60, 50, 80, 40], span: 3 },
    vary: { values: (r) => Array.from({ length: int(r, 2, 16) }, () => r() * 100), span: (r) => int(r, 1, 8) },
    contract: [[/^raw$/, 'box'], [/^smooth$/, 'box'], [/^note$/, 'text']],
    lib: `const mean = (v, k) => v.slice(k - 1).map((_, i) => v.slice(i, i + k).reduce((a, b) => a + b, 0) / k), points = (v, from) => v.map((y, i) => [40 + 12 * (i + from), 240 - 2 * y]);\n`,
    run: `function run({ values, span }, ui) {
  const a = span >= 1 ? mean(values, span) : [], last = a.length ? a[a.length - 1] : null;
  return { data: { average: a, last }, scene: [ui.polyline({ key: 'raw', points: points(values, 0), stroke: '@muted' }), a.length > 1 && ui.polyline({ key: 'smooth', points: points(a, span - 1), stroke: '@accent' }), ui.text({ key: 'note', x: 40, y: 270, content: last === null ? 'too short' : last.toFixed(1) })] };
}`,
    live: `defineModel(({ values, span }, ui) => {
  const a = ui.derived(() => span() >= 1 ? mean(values(), span()) : []), last = () => a().at(-1) ?? null;
  return { outputs: { average: a, last }, scene: [ui.polyline({ key: 'raw', points: () => points(values(), 0), stroke: '@muted' }), ui.when(() => a().length > 1, () => ui.polyline({ key: 'smooth', points: () => points(a(), span() - 1), stroke: '@accent' })), ui.text({ key: 'note', x: 40, y: 270, content: () => last()?.toFixed(1) ?? 'too short' })] };
});`,
  },
  {
    id: 'kanban', title: 'Board with three columns',
    brief: `A board of cards in three columns: todo, doing, done. Input: cards, a list of { id, title, col } with col one of those.
Column c (0, 1, 2) starts at x = 20 + 200 c. Its cards are stacked in the list's order, card n (from 0) at y = 70 + 48 n.
- head-<col>: a text with the column's name and how many cards it has: "todo (2)".
- card-<id>: a rect 180 × 40 there. card-<id>-title: a text with the title.
A card that changes column keeps its key. Output counts: { todo, doing, done }.`,
    inputs: { cards: [{ id: 'a', title: 'Fix fan', col: 'todo' }, { id: 'b', title: 'Order parts', col: 'doing' }, { id: 'c', title: 'Tune loop', col: 'todo' }] },
    vary: { cards: (r) => some(['a', 'b', 'c', 'd', 'e', 'f'])(r).map((id) => ({ id, title: 'Card ' + id, col: one('todo', 'doing', 'done')(r) })) },
    contract: [[/^head-/, 'text'], [/^card-.$/, 'box'], [/^card-.-title$/, 'text']],
    lib: `const COLS = ['todo', 'doing', 'done'], X = c => 20 + 200 * c;\n`,
    run: `function run({ cards }, ui) {
  const of = c => cards.filter(x => x.col === c);
  return { data: { counts: Object.fromEntries(COLS.map(c => [c, of(c).length])) }, scene: COLS.flatMap((c, k) => [ui.text({ key: 'head-' + c, x: X(k), y: 50, content: c + ' (' + of(c).length + ')' }), ...of(c).flatMap((x, n) => [ui.rect({ key: 'card-' + x.id, x: X(k), y: 70 + 48 * n, width: 180, height: 40, fill: '@surface' }), ui.text({ key: 'card-' + x.id + '-title', x: X(k) + 10, y: 94 + 48 * n, content: x.title })])]) };
}`,
    live: `defineModel(({ cards }, ui) => {
  const of = c => cards().filter(x => x.col === c);
  return { outputs: { counts: () => Object.fromEntries(COLS.map(c => [c, of(c).length])) }, scene: COLS.map((c, k) => [ui.text({ key: 'head-' + c, x: X(k), y: 50, content: () => c + ' (' + of(c).length + ')' }),
    ui.each(() => of(c), x => x.id, (x, id, n) => [ui.rect({ key: 'card-' + id, x: X(k), y: () => 70 + 48 * n(), width: 180, height: 40, fill: '@surface' }), ui.text({ key: 'card-' + id + '-title', x: X(k) + 10, y: () => 94 + 48 * n(), content: () => x().title })])]) };
});`,
  },
  {
    id: 'shares', title: 'Bar of shares',
    brief: `One bar split into shares. Input: parts, a list of { id, v, color } with v 0 or more.
The bar is 600 px wide from x = 20, at y = 40, 30 high; each part takes its share of the sum of v, side by side in the list's order.
- part-<id>: a rect for each part with v above 0, filled with its color.
- pct-<id>: a text with the share as a whole percentage ("12%"), only for parts at least 40 px wide.
- empty: a text "No data", only when the sum is 0 (then there are no parts).
Output shares: { <id>: its share, 0 to 1 } for every part in the list ({} when the sum is 0).`,
    inputs: { parts: [{ id: 'a', v: 5, color: '@series-1' }, { id: 'b', v: 3, color: '@series-2' }, { id: 'c', v: 0.2, color: '@series-3' }] },
    vary: { parts: (r) => some(['a', 'b', 'c', 'd', 'e'])(r).map((id) => ({ id, v: r() < 0.25 ? 0 : r() * 5, color: one(...colours)(r) })) },
    contract: [[/^part-/, 'box fill'], [/^pct-/, 'text'], [/^empty$/, 'text']],
    lib: `function split(parts) { const sum = parts.reduce((s, p) => s + p.v, 0); let x = 20; return sum ? parts.map(p => { const f = p.v / sum, q = { ...p, f, x, w: 600 * f }; x += q.w; return q; }) : []; }\n`,
    run: `function run({ parts }, ui) {
  const s = split(parts);
  return { data: { shares: Object.fromEntries(s.map(p => [p.id, p.f])) }, scene: [...s.filter(p => p.v > 0).flatMap(p => [ui.rect({ key: 'part-' + p.id, x: p.x, y: 40, width: p.w, height: 30, fill: p.color }), p.w >= 40 && ui.text({ key: 'pct-' + p.id, x: p.x + p.w / 2, y: 60, content: Math.round(100 * p.f) + '%' })]), !s.length && ui.text({ key: 'empty', x: 20, y: 60, content: 'No data' })] };
}`,
    live: `defineModel(({ parts }, ui) => {
  const s = ui.derived(() => split(parts()));
  return { outputs: { shares: () => Object.fromEntries(s().map(p => [p.id, p.f])) }, scene: [ui.each(() => s().filter(p => p.v > 0), p => p.id, (p, id) => [ui.rect({ key: 'part-' + id, x: () => p().x, y: 40, width: () => p().w, height: 30, fill: () => p().color }), ui.when(() => p().w >= 40, () => ui.text({ key: 'pct-' + id, x: () => p().x + p().w / 2, y: 60, content: () => Math.round(100 * p().f) + '%' }))]), ui.when(() => !s().length, () => ui.text({ key: 'empty', x: 20, y: 60, content: 'No data' }))] };
});`,
  },
  {
    id: 'walkers', title: 'Random walkers', clock: true,
    brief: `Random walkers that repeat for the same seed. Inputs: seed (a whole number, 1 or more), n (how many walkers) and running.
Random numbers: s starts as seed; each draw makes s = (s × 48271) mod 2147483647 and gives s / 2147483647.
All walkers start at (200, 150). Each clock step, however long, moves walker 0, then 1, and so on: x += (draw × 2 − 1) × 6, then y += (draw × 2 − 1) × 6.
When seed or n changes, everything starts again from the beginning.
- w-<i>: a circle of radius 4 at walker i. steps: a text such as "12 steps".
Outputs: steps, and far, the largest distance of a walker from the start (0 without walkers).`,
    inputs: { seed: 7, n: 4, running: true }, vary: { seed: (r) => int(r, 1, 50), n: (r) => int(r, 0, 8), running: flip('running') },
    contract: [[/^w-/, 'box'], [/^steps$/, 'text']],
    lib: `function walk(s, ps) { const draw = () => (s = s * 48271 % 2147483647) / 2147483647, out = ps.map(([x, y]) => { const a = x + (draw() * 2 - 1) * 6; return [a, y + (draw() * 2 - 1) * 6]; }); return [s, out]; }
const begin = (seed, n) => ({ s: seed, k: 0, ps: Array.from({ length: Math.max(0, n) }, () => [200, 150]) }), far = ps => Math.max(0, ...ps.map(([x, y]) => Math.hypot(x - 200, y - 150)));\n`,
    run: `defineModel({ state: () => ({ m: null, t: null }), resetOn: ['seed', 'n'],
  run({ seed, n, t }, ui, st) {
    st.m ??= begin(seed, n);
    if (st.t !== null && t !== st.t) { const [s, ps] = walk(st.m.s, st.m.ps); st.m = { s, ps, k: st.m.k + 1 }; } st.t = t;
    return { data: { steps: st.m.k, far: far(st.m.ps) }, scene: [...st.m.ps.map(([x, y], i) => ui.circle({ key: 'w-' + i, cx: x, cy: y, r: 4 })), ui.text({ key: 'steps', x: 20, y: 20, content: st.m.k + ' steps' })] };
  } });`,
    live: `defineModel(({ seed, n, running }, ui) => {
  const m = ui.state(() => begin(seed(), n()));
  ui.tick(() => { const [s, ps] = walk(m().s, m().ps); m.set({ s, ps, k: m().k + 1 }); }, { while: running });
  return { outputs: { steps: () => m().k, far: () => far(m().ps) }, scene: [ui.each(() => m().ps, (_, i) => i, (p, key) => ui.circle({ key: 'w-' + key, cx: () => p()[0], cy: () => p()[1], r: 4 })), ui.text({ key: 'steps', x: 20, y: 20, content: () => m().k + ' steps' })] };
});`,
  },
  {
    id: 'sequencer', title: 'Step sequencer', clock: true, press: ['clear'], tap: /^pad-/,
    brief: `A step sequencer of 4 rows × 8 columns. Inputs: bpm and running. Which pads are on is the model's own memory: none at first.
A playhead starts at column 0. Its position p starts at 0 and grows by dt × bpm / 15 in each step of dt seconds; it is over column floor(p) mod 8.
- pad-<row>-<column>, both from 0: a rect 34 × 34 at (20 + 40 × column, 20 + 40 × row), filled '@accent' when on, else '@surface', with the stroke '@ink' when the playhead is over its column, else '@grid'. Pressing it (a drag that ends) turns it on or off.
Action clear: all pads off; the playhead goes on.
Outputs: column (under the playhead) and sounding (the rows, in order, of the pads that are on in that column).`,
    inputs: { bpm: 97, running: true }, vary: { bpm: one(97, 127, 151), running: flip('running') },
    contract: [[/^pad-/, 'box fill stroke']],
    lib: `const ROWS = [0, 1, 2, 3], COLS = [0, 1, 2, 3, 4, 5, 6, 7];\n`,
    run: `defineModel({ state: () => ({ on: {}, p: 0, t: null }), actions: { clear(a, i, s) { s.on = {}; }, tap({ key, phase }, i, s) { if (phase === 'end') s.on[key] = !s.on[key]; } },
  run({ bpm, t }, ui, s) {
    if (s.t !== null) s.p += (t - s.t) * bpm / 15; s.t = t;
    const c = Math.floor(s.p) % 8;
    return { data: { column: c, sounding: ROWS.filter(r => s.on['pad-' + r + '-' + c]) }, scene: ROWS.flatMap(r => COLS.map(k => { const key = 'pad-' + r + '-' + k; return ui.rect({ key, x: 20 + 40 * k, y: 20 + 40 * r, width: 34, height: 34, fill: s.on[key] ? '@accent' : '@surface', stroke: k === c ? '@ink' : '@grid', drag: { action: 'tap' } }); })) };
  } });`,
    live: `defineModel(({ bpm, running }, ui) => {
  const on = ui.state({}), p = ui.state(0), c = ui.derived(() => Math.floor(p()) % 8);
  ui.tick(dt => p.update(x => x + dt * bpm() / 15), { while: running });
  return { outputs: { column: c, sounding: () => ROWS.filter(r => on()['pad-' + r + '-' + c()]) }, actions: { clear() { on.set({}); }, tap({ key, phase }) { if (phase === 'end') on.update(o => ({ ...o, [key]: !o[key] })); } },
    scene: ROWS.map(r => COLS.map(k => { const key = 'pad-' + r + '-' + k; return ui.rect({ key, x: 20 + 40 * k, y: 20 + 40 * r, width: 34, height: 34, fill: () => on()[key] ? '@accent' : '@surface', stroke: () => k === c() ? '@ink' : '@grid', drag: { action: 'tap' } }); })) };
});`,
  },
  {
    id: 'ruler', title: 'Measuring tool', press: ['clear'], drag: /^canvas$/,
    brief: `A tool for measuring distances. Input: scale, how many millimetres one px is.
- canvas: a rect at (0, 0), 400 × 300, the person strokes across. During a stroke, ruler is a line from where it started to the pointer, and ruler-label a text with that distance in millimetres to one decimal ("12.5 mm"). Both are there only during a stroke.
- When a stroke ends, its line stays as m-<k>, k = 1, 2, 3 … in the order drawn, with m-<k>-label its distance as above. A cancelled stroke leaves nothing.
Kept lines stay where they are when scale changes; their labels follow it.
Action clear: removes the kept lines; the next is m-1 again. Outputs: count (kept lines) and longest (in millimetres, 0 without any).`,
    inputs: { scale: 0.25 }, vary: { scale: real(0.1, 2) },
    contract: [[/^canvas$/, 'box'], [/^ruler$/, 'ends'], [/^ruler-label$/, 'text'], [/^m-\d+$/, 'ends'], [/^m-\d+-label$/, 'text']],
    lib: `const span = l => Math.hypot(l[1][0] - l[0][0], l[1][1] - l[0][1]), mm = (l, k) => (span(l) * k).toFixed(1) + ' mm';\n`,
    run: `defineModel({ state: () => ({ now: null, kept: [] }), actions: { clear(a, i, s) { s.kept = []; }, pull({ phase, start, current }, i, s) { s.now = phase === 'move' ? [start, current] : null; if (phase === 'end') s.kept.push([start, current]); } },
  run({ scale }, ui, s) {
    const draw = (key, l) => [ui.line({ key, x1: l[0][0], y1: l[0][1], x2: l[1][0], y2: l[1][1], stroke: '@accent' }), ui.text({ key: key + '-label', x: l[1][0], y: l[1][1], content: mm(l, scale) })];
    return { data: { count: s.kept.length, longest: Math.max(0, ...s.kept.map(l => span(l) * scale)) }, scene: [ui.rect({ key: 'canvas', x: 0, y: 0, width: 400, height: 300, fill: '@surface', drag: { action: 'pull' } }), ...s.kept.flatMap((l, i) => draw('m-' + (i + 1), l)), ...(s.now ? draw('ruler', s.now) : [])] };
  } });`,
    live: `defineModel(({ scale }, ui) => {
  const now = ui.state(null), kept = ui.state([]);
  const draw = (key, l) => [ui.line({ key, x1: () => l()[0][0], y1: () => l()[0][1], x2: () => l()[1][0], y2: () => l()[1][1], stroke: '@accent' }), ui.text({ key: key + '-label', x: () => l()[1][0], y: () => l()[1][1], content: () => mm(l(), scale()) })];
  return { outputs: { count: () => kept().length, longest: () => Math.max(0, ...kept().map(l => span(l) * scale())) }, actions: { clear() { kept.set([]); }, pull({ phase, start, current }) { now.set(phase === 'move' ? [start, current] : null); if (phase === 'end') kept.update(k => [...k, [start, current]]); } },
    scene: [ui.rect({ key: 'canvas', x: 0, y: 0, width: 400, height: 300, fill: '@surface', drag: { action: 'pull' } }), ui.each(kept, (_, i) => i + 1, (l, k) => draw('m-' + k, l)), ui.when(now, () => draw('ruler', now))] };
});`,
  },
  {
    id: 'tiles', title: 'Tiles that fill the box', sized: true,
    brief: `Tiles that fill the box the layout gives the model (ui.size). Input: n, how many tiles.
Tiles are 60 high with gaps of 10 between them, both ways. There are as many columns as fit with tiles at least 90 wide, never fewer than 1; the tiles then share the width equally. While the box has no width yet (0), use 400.
- tile-<i>, from 0, row by row from (0, 0): a rect. num-<i>: a text with i + 1.
Outputs: columns, and height, from the top of the first row to the bottom of the last (0 without tiles).`,
    inputs: { n: 7 }, vary: { n: (r) => int(r, 0, 14) },
    contract: [[/^tile-/, 'box'], [/^num-/, 'text']],
    lib: `const lay = (n, W) => { W = W || 400; const columns = Math.max(1, Math.floor((W + 10) / 100)), w = (W - 10 * (columns - 1)) / columns; return { columns, w, height: n > 0 ? Math.ceil(n / columns) * 70 - 10 : 0, at: i => [(i % columns) * (w + 10), Math.floor(i / columns) * 70] }; };\n`,
    run: `function run({ n }, ui) {
  const l = lay(n, ui.size.width);
  return { data: { columns: l.columns, height: l.height }, scene: Array.from({ length: Math.max(0, n) }, (_, i) => { const [x, y] = l.at(i); return [ui.rect({ key: 'tile-' + i, x, y, width: l.w, height: 60, fill: '@surface' }), ui.text({ key: 'num-' + i, x: x + 10, y: y + 30, content: String(i + 1) })]; }).flat() };
}`,
    live: `defineModel(({ n }, ui) => {
  const l = ui.derived(() => lay(n(), ui.size().width));
  return { outputs: { columns: () => l().columns, height: () => l().height }, scene: ui.each(() => Array.from({ length: Math.max(0, n()) }, (_, i) => i), i => i, (_, key) => { const at = () => l().at(+key); return [ui.rect({ key: 'tile-' + key, x: () => at()[0], y: () => at()[1], width: () => l().w, height: 60, fill: '@surface' }), ui.text({ key: 'num-' + key, x: () => at()[0] + 10, y: () => at()[1] + 30, content: String(+key + 1) })]; }) };
});`,
  },
  {
    id: 'lights', title: 'Traffic light', clock: true, press: ['walk'],
    brief: `A traffic light. Inputs: green, amber, red (how long each lasts, in seconds) and running.
It starts green. Each step of dt seconds adds dt to the time in the present phase; when that reaches the phase's length (as the input says now), the next phase begins at time 0: green → amber → red → green. At most one change a step.
- lamp-red, lamp-amber, lamp-green: circles of radius 20 at (60, 60), (60, 110), (60, 160). The one that is lit is filled '@warn', '@series-3' or '@good' in that order; the others '@grid'.
Action walk (a pedestrian presses the button): when green, amber begins at once. Otherwise nothing happens.
Outputs: phase ('green', 'amber' or 'red') and cars, how many times green has begun after the start.`,
    inputs: { green: 0.9, amber: 0.3, red: 0.7, running: true },
    vary: { green: one(0.5, 0.7, 0.9), amber: one(0.3, 0.5), red: one(0.5, 0.7, 0.9), running: flip('running') },
    contract: [[/^lamp-/, 'box fill']],
    lib: `const NEXT = { green: 'amber', amber: 'red', red: 'green' }, LAMPS = [['red', '@warn', 60], ['amber', '@series-3', 110], ['green', '@good', 160]];\n`,
    run: `defineModel({ state: () => ({ phase: 'green', e: 0, cars: 0, t: null }), actions: { walk(a, i, s) { if (s.phase === 'green') { s.phase = 'amber'; s.e = 0; } } },
  run(inputs, ui, s) {
    if (s.t !== null && inputs.t !== s.t) { s.e += inputs.t - s.t; if (s.e >= inputs[s.phase]) { s.phase = NEXT[s.phase]; s.e = 0; if (s.phase === 'green') s.cars++; } } s.t = inputs.t;
    return { data: { phase: s.phase, cars: s.cars }, scene: LAMPS.map(([k, c, y]) => ui.circle({ key: 'lamp-' + k, cx: 60, cy: y, r: 20, fill: s.phase === k ? c : '@grid' })) };
  } });`,
    live: `defineModel((inputs, ui) => {
  const s = ui.state({ phase: 'green', e: 0 }), cars = ui.state(0);
  ui.tick(dt => { const { phase, e } = s(); if (e + dt < inputs[phase]()) return s.set({ phase, e: e + dt }); s.set({ phase: NEXT[phase], e: 0 }); if (phase === 'red') cars.update(n => n + 1); }, { while: inputs.running });
  return { outputs: { phase: () => s().phase, cars }, actions: { walk() { if (s().phase === 'green') s.set({ phase: 'amber', e: 0 }); } }, scene: LAMPS.map(([k, c, y]) => ui.circle({ key: 'lamp-' + k, cx: 60, cy: y, r: 20, fill: () => s().phase === k ? c : '@grid' })) };
});`,
  },
  {
    id: 'brush', title: 'Brush over a scatter plot', drag: /^area$/,
    brief: `Selecting points with a brush. Input: points, a list of { id, x, y } in px.
- area: a rect at (0, 0), 400 × 300, the person strokes over. pt-<id>: a circle of radius 5 at each point.
A stroke selects the box between where it started and the pointer. brush: a rect of that box, there during the stroke and after it, until another stroke replaces it. If the box is less than 4 px wide or less than 4 px high there is no brush. A cancelled stroke puts back the brush there was before it, if any.
Points inside the brush (edges included) are filled '@accent', the others, and all of them when there is no brush, '@muted'.
Output selected: the ids of the points inside, in the list's order.`,
    inputs: { points: [{ id: 'a', x: 60, y: 80 }, { id: 'b', x: 200, y: 150 }, { id: 'c', x: 320, y: 220 }, { id: 'd', x: 150, y: 40 }] },
    vary: { points: (r) => some(['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'])(r).map((id) => ({ id, x: r() * 400, y: r() * 300 })) },
    contract: [[/^area$/, 'box'], [/^pt-/, 'box fill'], [/^brush$/, 'box']],
    lib: `const boxOf = ([a, b], [c, d]) => { const x = Math.min(a, c), y = Math.min(b, d), w = Math.abs(a - c), h = Math.abs(b - d); return w < 4 || h < 4 ? null : { x, y, w, h }; }, holds = (b, p) => !!b && p.x >= b.x && p.x <= b.x + b.w && p.y >= b.y && p.y <= b.y + b.h;\n`,
    run: `defineModel({ state: () => ({ box: null, before: undefined }), actions: { brush({ phase, start, current }, i, s) { if (s.before === undefined) s.before = s.box; s.box = phase === 'cancel' ? s.before : boxOf(start, current); if (phase !== 'move') s.before = undefined; } },
  run({ points }, ui, s) {
    const b = s.box;
    return { data: { selected: points.filter(p => holds(b, p)).map(p => p.id) }, scene: [ui.rect({ key: 'area', x: 0, y: 0, width: 400, height: 300, fill: '@surface', drag: { action: 'brush' } }), b && ui.rect({ key: 'brush', x: b.x, y: b.y, width: b.w, height: b.h, fill: '@accent-soft', inert: true }), ...points.map(p => ui.circle({ key: 'pt-' + p.id, cx: p.x, cy: p.y, r: 5, fill: holds(b, p) ? '@accent' : '@muted', inert: true }))] };
  } });`,
    live: `defineModel(({ points }, ui) => {
  const box = ui.state(null), before = ui.state(undefined);
  return { outputs: { selected: () => points().filter(p => holds(box(), p)).map(p => p.id) }, actions: { brush({ phase, start, current }) { if (before() === undefined) before.set(box()); box.set(phase === 'cancel' ? before() : boxOf(start, current)); if (phase !== 'move') before.set(undefined); } },
    scene: [ui.rect({ key: 'area', x: 0, y: 0, width: 400, height: 300, fill: '@surface', drag: { action: 'brush' } }), ui.when(box, () => ui.rect({ key: 'brush', x: () => box().x, y: () => box().y, width: () => box().w, height: () => box().h, fill: '@accent-soft', inert: true })),
      ui.each(points, p => p.id, (p, id) => ui.circle({ key: 'pt-' + id, cx: () => p().x, cy: () => p().y, r: 5, fill: () => holds(box(), p()) ? '@accent' : '@muted', inert: true }))] };
});`,
  },
  {
    id: 'units', title: 'Table in chosen units',
    brief: `A table of lengths in a chosen unit. Inputs: rows, a list of { id, name, mm } where mm is a number (a negative one is a mistake), and unit: 'mm', 'cm' or 'in' (25.4 mm).
Row i, from 0, is at y = 40 + 24 i.
- name-<id>: a text with the name. val-<id>: a text at the same y with the length and the unit, to 0 decimals in mm, 1 in cm and 2 in inches ("12.7 cm"), filled '@ink'; or "invalid", filled '@warn', when mm is negative.
- total: a text "Total " and the sum of the valid lengths, written the same way ("Total 0 mm" without any).
Output valid: how many rows are valid.`,
    inputs: { rows: [{ id: 'a', name: 'Shaft', mm: 127 }, { id: 'b', name: 'Collar', mm: 18.5 }, { id: 'c', name: 'Shim', mm: -1 }], unit: 'mm' },
    vary: { rows: (r) => some(['a', 'b', 'c', 'd', 'e'])(r).map((id) => ({ id, name: 'Part ' + id + int(r, 1, 2), mm: r() < 0.25 ? -r() * 10 : r() * 300 })), unit: one('mm', 'cm', 'in') },
    contract: [[/^name-/, 'text y'], [/^val-/, 'text fill y'], [/^total$/, 'text']],
    lib: `const UNITS = { mm: [1, 0], cm: [10, 1], in: [25.4, 2] }, show = (mm, u) => (mm / UNITS[u][0]).toFixed(UNITS[u][1]) + ' ' + u, good = rows => rows.filter(r => r.mm >= 0), total = rows => good(rows).reduce((s, r) => s + r.mm, 0);\n`,
    run: `function run({ rows, unit }, ui) {
  return { data: { valid: good(rows).length }, scene: [...rows.flatMap((r, i) => [ui.text({ key: 'name-' + r.id, x: 20, y: 40 + 24 * i, content: r.name }), ui.text({ key: 'val-' + r.id, x: 200, y: 40 + 24 * i, content: r.mm >= 0 ? show(r.mm, unit) : 'invalid', fill: r.mm >= 0 ? '@ink' : '@warn' })]), ui.text({ key: 'total', x: 20, y: 20, content: 'Total ' + show(total(rows), unit) })] };
}`,
    live: `defineModel(({ rows, unit }, ui) => ({ outputs: { valid: () => good(rows()).length }, scene: [
  ui.each(rows, r => r.id, (r, id, i) => { const ok = () => r().mm >= 0, y = () => 40 + 24 * i(); return [ui.text({ key: 'name-' + id, x: 20, y, content: () => r().name }), ui.text({ key: 'val-' + id, x: 200, y, content: () => ok() ? show(r().mm, unit()) : 'invalid', fill: () => ok() ? '@ink' : '@warn' })]; }),
  ui.text({ key: 'total', x: 20, y: 20, content: () => 'Total ' + show(total(rows()), unit()) })] }));`,
  },
];
