// The programs of the pair: the same text runs in Iron and on the plain page. `a` is what the handle drags, 0 to 1.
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
export const PROGRAMS = { FLAT, BARS, GROUP, HANDLE, SOLID };
/** What each page holds. The 3D picture's box is in the page's px, and its camera in the scene's units. */
export const PAGES = { still: ['HANDLE'], bars: ['HANDLE', 'BARS'], group: ['HANDLE', 'GROUP'], flat: ['HANDLE', 'FLAT'], solid: ['HANDLE', 'SOLID'], both: ['HANDLE', 'FLAT', 'SOLID'] };
export const VIEW = { x: 40, y: 480, width: 1080, height: 300, eye: [1.9, 0.9, 2.4], at: [0.95, -0.25, 0], fov: 0.6, start: 0.2 };
