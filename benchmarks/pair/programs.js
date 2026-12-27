// The programs of the pair: the same text runs in Iron and on the plain page. `a` is what the handle drags, 0 to 1.
// The longer ones are in `scenes`.
import clock from './scenes/clock.js' with { type: 'text' };
import quicksort from './scenes/quicksort.js' with { type: 'text' };
import mergesort from './scenes/mergesort.js' with { type: 'text' };
import paths from './scenes/paths.js' with { type: 'text' };
import trace from './scenes/trace.js' with { type: 'text' };
import bench from './scenes/bench.js' with { type: 'text' };
import bench3 from './scenes/bench3.js' with { type: 'text' };
import ising from './scenes/ising.js' with { type: 'text' };
import board from './scenes/board.js' with { type: 'text' };
import board2 from './scenes/board2.js' with { type: 'text' };
import board3 from './scenes/board3.js' with { type: 'text' };
import orbits from './scenes/orbits.js' with { type: 'text' };
import arm from './scenes/arm.js' with { type: 'text' };
import arm2 from './scenes/arm2.js' with { type: 'text' };
import arm3 from './scenes/arm3.js' with { type: 'text' };
import drum from './scenes/drum.js' with { type: 'text' };
import drum2 from './scenes/drum2.js' with { type: 'text' };
import drum3 from './scenes/drum3.js' with { type: 'text' };
import swings from './scenes/swings.js' with { type: 'text' };
import swings2 from './scenes/swings2.js' with { type: 'text' };
import swings3 from './scenes/swings3.js' with { type: 'text' };
import day from './scenes/day.js' with { type: 'text' };
const FLAT = `defineModel(({ a }, ui) => {
  const wave = i => 0.5 + 0.5 * Math.sin(i / 9 + 6 * a());
  return { scene: [
    Array.from({ length: 30 }, (_, i) => ui.line({ key: 'g' + i, x1: 40, y1: 40 + i * 12, x2: 1120, y2: 40 + i * 12, stroke: '#dde2ea', strokeWidth: 1 })),
    Array.from({ length: 120 }, (_, i) => ui.rect({ key: 'b' + i, x: 40 + i * 9, y: () => 240 - 180 * wave(i), width: 6, height: () => 180 * wave(i), fill: '#3b82f6' })),
    Array.from({ length: 60 }, (_, i) => ui.circle({ key: 'd' + i, cx: 44 + i * 18, cy: () => 320 + 40 * Math.cos(i / 5 + 8 * a()), r: 4, fill: '#16a34a' })),
    ui.path({ key: 'c', xy: () => Float32Array.from({ length: 400 }, (_, k) => k % 2 ? 320 + 45 * Math.sin(k / 30 + 9 * a()) : 40 + k * 2.7), stroke: '#ef4444', strokeWidth: 2, fill: 'none' }),
    Array.from({ length: 12 }, (_, i) => ui.text({ key: 't' + i, x: 40 + i * 90, y: 385, content: () => (100 * wave(i * 9)).toFixed(1), fontSize: 14, fill: '#111827', dominantBaseline: 'hanging' })),
  ] };
});`;
// The bars alone: what one changed rectangle costs.
const BARS = `defineModel(({ a }, ui) => {
  const wave = i => 0.5 + 0.5 * Math.sin(i / 9 + 6 * a());
  return { scene: Array.from({ length: 120 }, (_, i) => ui.rect({ key: 'b' + i, x: 40 + i * 9, y: () => 240 - 180 * wave(i), width: 6, height: () => 180 * wave(i), fill: '#3b82f6' })) };
});`;
// The same bars, still, in a group that moves: what a group costs that is worked into each of its shapes.
const GROUP = `defineModel(({ a }, ui) => ({ scene: ui.group({ key: 'all', x: () => 60 * a(), y: () => 30 * a(), children: Array.from({ length: 120 }, (_, i) => ui.rect({ key: 'b' + i, x: 40 + i * 9, y: 240 - (i * 37 % 180), width: 6, height: i * 37 % 180, fill: '#3b82f6' })) }) }))`;
const HANDLE = `defineModel(({ a }, ui) => ({ scene: [
  ui.line({ key: 'track', x1: 100, y1: 440, x2: 1000, y2: 440, stroke: '#9ca3af', strokeWidth: 4 }),
  ui.circle({ key: 'handle', cx: () => 100 + 900 * a(), cy: 440, r: 14, fill: '#f97316', drag: { axis: 'x', drives: ui.input('a'), value: () => a(), scale: 1 / 900, min: 0, max: 1 } }),
] }));`;
const SOLID = `defineModel(({ a }, ui) => {
  const N = 56, y = x => -0.5 * a() * x * x * (3 - x) / 2;
  const piece = i => {
    const p = ui.derived(() => { const xa = 2 * i / N, xb = 2 * (i + 1) / N, ya = y(xa), yb = y(xb), th = Math.atan2(yb - ya, xb - xa); return { x: (xa + xb) / 2, y: (ya + yb) / 2, th, len: Math.hypot(xb - xa, yb - ya) * 1.02 }; });
    const box = (key, side, size, color) => ui.mesh3d({ key: key + i, shape: 'box', pos: () => [p().x - Math.sin(p().th) * side, p().y + Math.cos(p().th) * side, 0], rot: () => [0, 0, p().th], scale: () => [p().len, ...size], color, roughness: 0.6 });
    return [box('web', 0, [0.13, 0.01], '#94a3b8'), box('top', 0.07, [0.012, 0.12], '#3b82f6'), box('bot', -0.07, [0.012, 0.12], '#ef4444')];
  };
  return { scene: [Array.from({ length: N }, (_, i) => piece(i)), ui.mesh3d({ key: 'wall', shape: 'box', pos: [-0.05, -0.1, 0], scale: [0.08, 0.8, 0.5], color: '#64748b', roughness: 0.6 })] };
});`;
// Ten kinds of page written on 26 December before any of them was measured, to see whether what was gained on the first ones holds.
const NETWORK = `defineModel(({ a }, ui) => {
  const n = 80, at = i => { const r = 60 + (i * 53 % 110), t = i * 2.4 + 2 * a() * (1 + i % 3); return [560 + 3.6 * r * Math.cos(t), 215 + r * Math.sin(t)]; };
  const p = Array.from({ length: n }, (_, i) => ui.derived(() => at(i)));
  return { scene: [
    Array.from({ length: 160 }, (_, k) => { const u = p[k % n], v = p[(k * 7 + 3) % n]; return ui.line({ key: 'l' + k, x1: () => u()[0], y1: () => u()[1], x2: () => v()[0], y2: () => v()[1], stroke: '#94a3b8', strokeWidth: 1 }); }),
    p.map((q, i) => ui.circle({ key: 'n' + i, cx: () => q()[0], cy: () => q()[1], r: 5, fill: '#7c3aed', stroke: '#ffffff', strokeWidth: 1.5 })) ] };
});`;
const HEAT = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 600 }, (_, i) => ui.rect({ key: 'h' + i, x: 40 + (i % 30) * 36, y: 40 + Math.floor(i / 30) * 18, width: 34, height: 16,
  fill: () => { const v = Math.round(127 + 120 * Math.sin((i % 30) / 5 + 9 * a()) * Math.cos(i / 130)); return 'rgb(' + v + ',80,' + (255 - v) + ')'; } })) }))`;
const CURVES = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 24 }, (_, c) => ui.path({ key: 'c' + c, stroke: ['#2563eb', '#dc2626', '#059669'][c % 3], strokeWidth: 1.5, fill: 'none',
  xy: () => Float32Array.from({ length: 400 }, (_, k) => k % 2 ? 215 + 160 * Math.sin(k / 40 + c / 4 + 5 * a()) * Math.cos(c / 9) : 40 + k * 2.7) })) }))`;
const WORDS = `defineModel(({ a }, ui) => { const w = ['pressure', 'inlet', 'valve 12', 'sensor', 'flow rate', 'chamber', 'outlet', 'pump']; return { scene: Array.from({ length: 80 }, (_, i) => ui.text({ key: 'w' + i, x: () => 60 + (i % 10) * 105 + 40 * Math.sin(6 * a() + i), y: () => 50 + Math.floor(i / 10) * 44 + 12 * Math.cos(5 * a() + i), content: w[i % 8], fontSize: 13, fill: '#111827', dominantBaseline: 'hanging' })) }; })`;
const READOUTS = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 100 }, (_, i) => ui.text({ key: 'r' + i, x: 50 + (i % 10) * 106, y: 40 + Math.floor(i / 10) * 36, content: () => (1000 * Math.sin(i / 3 + 4 * a())).toFixed(2), fontSize: 14, fill: '#111827', dominantBaseline: 'hanging' })) }))`;
const LIST = `defineModel(({ a }, ui) => { const items = ui.derived(() => { const from = Math.round(a() * 60); return Array.from({ length: 100 }, (_, i) => ({ id: from + i, i })); });
  return { scene: ui.each(items, d => d.id, (d, key) => ui.rect({ key: 'i' + key, x: () => 40 + (d().i % 20) * 54, y: () => 40 + Math.floor(d().i / 20) * 70, width: 48, height: 60, fill: '#0ea5e9' })) }; })`;
const FADED = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 60 }, (_, i) => ui.circle({ key: 'f' + i, cx: () => 100 + (i * 97 % 960) + 30 * Math.sin(5 * a() + i), cy: 60 + (i * 61 % 310), r: 40, fill: '#f59e0b', stroke: '#92400e', strokeWidth: 3, opacity: () => 0.3 + 0.25 * Math.sin(6 * a() + i) })) }))`;
const SPARSE = `defineModel(({ a }, ui) => ({ scene: [
  Array.from({ length: 1500 }, (_, i) => ui.rect({ key: 's' + i, x: 40 + (i % 60) * 18, y: 40 + Math.floor(i / 60) * 15, width: 15, height: 12, fill: i % 2 ? '#cbd5e1' : '#e2e8f0' })),
  Array.from({ length: 5 }, (_, i) => ui.circle({ key: 'm' + i, cx: () => 60 + 1000 * ((a() + i / 5) % 1), cy: 70 + i * 70, r: 12, fill: '#e11d48' })) ] }))`;
const SCATTER = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 800 }, (_, i) => ui.circle({ key: 'q' + i, cx: () => 560 + (100 + i / 2) * Math.cos(i * 2.399 + 3 * a()), cy: () => 215 + (40 + i / 6) * Math.sin(i * 2.399 + 3 * a()), r: 3, fill: '#0f766e' })) }))`;
const SPIN = `defineModel(({ a }, ui) => ({ scene: Array.from({ length: 300 }, (_, i) => { const t = () => i * 0.35 + 3 * a(); return ui.mesh3d({ key: 'b' + i, shape: 'box', pos: () => [0.95 + (0.2 + i / 500) * Math.cos(t()), -0.6 + i / 400, (0.2 + i / 500) * Math.sin(t())], rot: () => [0, -t(), 0], scale: [0.05, 0.03, 0.03], color: ['#3b82f6', '#ef4444', '#94a3b8'][i % 3], roughness: 0.6 }); }) }))`;
export const PROGRAMS = { FLAT, HANDLE, SOLID, BARS, GROUP, NETWORK, HEAT, CURVES, WORDS, READOUTS, LIST, FADED, SPARSE, SCATTER, SPIN, clock, quicksort, mergesort, paths, trace, bench, bench3, ising, board, board2, board3, orbits, arm, arm2, arm3, drum, drum2, drum3, swings, swings2, swings3, day };
const flat = (...all) => [{ use: 'HANDLE' }, ...all.map((use) => ({ use }))], solid = (use, reads) => ({ use, reads, in: 'solid' });
/** Every output of one program, read by another under the same name. */
const from = (of, ...names) => Object.fromEntries(names.map((n) => [n, [of, n]]));
/**
 * What each page holds: programs, what they read of those before them, and which are in the 3D picture. In a page that
 * `PLAYS` the programs' own clocks run and nothing is dragged.
 */
export const PAGES = {
  still: flat(), bars: flat('BARS'), group: flat('GROUP'), flat: flat('FLAT'), solid: [...flat(), solid('SOLID')], both: [...flat('FLAT'), solid('SOLID')],
  network: flat('NETWORK'),
  heat: flat('HEAT'),
  curves: flat('CURVES'),
  words: flat('WORDS'),
  readouts: flat('READOUTS'),
  list: flat('LIST'),
  faded: flat('FADED'),
  sparse: flat('SPARSE'),
  scatter: flat('SCATTER'),
  spin: [...flat(), solid('SPIN')],
  quicksort: flat('quicksort'), mergesort: flat('mergesort'), paths: flat('paths'), day: flat('day'),
  optics: [...flat('trace'), { use: 'bench', reads: from('trace', 'rays', 'focus', 'radius') }, solid('bench3', from('trace', 'rays', 'radius'))],
  board: [...flat('board'), { use: 'board2', reads: from('board', 'pads', 'vias', 'gaps', 'pitch') }, solid('board3', from('board', 'pads', 'vias'))],
  arm: [...flat('arm'), { use: 'arm2', reads: from('arm', 'joints', 'all', 'tip', 'at', 'path') }, solid('arm3', from('arm', 'joints', 'tip', 'path'))],
  replay: [{ use: 'clock', inputs: { period: 14 } }, { use: 'quicksort', reads: { a: ['clock', 't'] } }],
  ising: flat('ising'), orbits: flat('orbits'),
  drum: [...flat('drum'), { use: 'drum2', reads: from('drum', 'heights') }, solid('drum3', from('drum', 'heights'))],
  swings: [...flat('swings'), { use: 'swings2', reads: from('swings', 'swing', 'time') }, solid('swings3', from('swings', 'swing'))],
};
export const PLAYS = ['replay', 'ising', 'orbits', 'drum', 'swings'];
export const VIEW = { x: 40, y: 480, width: 1080, height: 300, eye: [1.9, 0.9, 2.4], at: [0.95, -0.25, 0], fov: 0.6, start: 0.2 };
