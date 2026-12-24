// The beam bent under its load, drawn 20 times as far, in 56 pieces coloured by their stress. 1 unit = 1 m.
const PIECES = 56, still = { roughness: 0.55, metallic: 0 };

defineModel(({ beam, a: at }, ui) => {
  // The section never changes: what does is P and a.
  const [L, h, b, tf, tw, scale, P, a, EI, W, bands] = ['L', 'h', 'b', 'tf', 'tw', 'scale', 'P', 'a', 'EI', 'W', 'bands'].map(k => ui.derived(() => beam()[k]));
  const y = x => { const Pn = P() * 1000; return -(x <= a() ? Pn * x * x * (3 * a() - x) : Pn * a() * a() * (3 * x - a())) / (6 * EI()) * scale(); };
  const piece = i => {
    const p = ui.derived(() => {
      const xa = i * L() / PIECES, xb = (i + 1) * L() / PIECES, ya = y(xa), yb = y(xb), th = Math.atan2(yb - ya, xb - xa), off = h() / 2 - tf() / 2;
      return { x: (xa + xb) / 2, y: (ya + yb) / 2, th, len: Math.hypot(xb - xa, yb - ya) * 1.02, dx: -Math.sin(th) * off, dy: Math.cos(th) * off };
    });
    const color = ui.derived(() => { const s = P() * Math.max(a() - p().x, 0) * 1e3 / W() / 1e6; let k = 0; bands().forEach((v, j) => { if (j && s >= v) k = j; }); return '@stress-' + (k + 1); });
    const box = (key, side, size) => ui.mesh3d({ key: key + i, shape: 'box', pos: () => [p().x + side * p().dx, p().y + side * p().dy, 0], rot: () => [0, 0, p().th], scale: () => [p().len, ...size()], color, ...still });
    return [box('web', 0, () => [h() - 2 * tf(), tw()]), box('tf', 1, () => [tf(), b()]), box('bf', -1, () => [tf(), b()])];
  };
  // Where it was, unloaded.
  const ghost = (key, points) => ui.polyline3({ key, points, color: '@steel', opacity: 0.8 });
  const edge = (key, y, z) => ghost(key, () => [[0, y * h(), z * b()], [L(), y * h(), z * b()]]);
  // The load: an arrow standing on the beam, as long as it is heavy.
  const head = 0.075, shaft = () => 0.16 + 0.026 * P(), arrow = ui.arrow({ length: () => head + shaft(), shaftRadius: 0.009, headRadius: 0.032, headLength: head, segments: 24 });
  return { scene: [
    Array.from({ length: PIECES }, (_, i) => piece(i)),
    ui.mesh3d({ key: 'wall', shape: 'box', pos: [-0.05, -0.08, 0], scale: [0.08, 0.72, 0.46], color: '@steel', roughness: 0.9 }),
    ui.mesh3d({ key: 'plate', shape: 'box', pos: [0.006, 0, 0], scale: [0.012, 0.24, 0.17], color: '@steel', roughness: 0.6, metallic: 0.3 }),
    edge('g-topf', 0.5, 0.5), edge('g-topb', 0.5, -0.5), edge('g-botf', -0.5, 0.5), edge('g-botb', -0.5, -0.5),
    ghost('g-end', () => [[1, 1], [-1, 1], [-1, -1], [1, -1], [1, 1]].map(([i, j]) => [L(), i * h() / 2, j * b() / 2])),
    ui.mesh3d({ key: 'load', shape: 'indexed', castShadow: false, geometry: arrow, rot: [0, 0, -Math.PI / 2], pos: () => [a(), y(a()) + h() / 2 + 0.004 + head + shaft(), 0], color: '@accent', roughness: 0.4,
      drag: { axis: 'x', drives: ui.input('a'), value: at, scale: 1, min: 0.2, max: L, snap: [0.5, 1, 1.5, 2] } }),
    ui.polyline3({ key: 'tip-dim', points: () => [[0.05, 0], [0.09, 0], [0.07, 0], [0.07, y(L())], [0.05, y(L())], [0.09, y(L())]].map(([x, y]) => [L() + x, y, 0]), color: '@ink' }),
  ] };
});
