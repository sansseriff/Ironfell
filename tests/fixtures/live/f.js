const S = 0.1, RAMP = [[44,90,214],[31,176,196],[155,211,90],[246,184,58],[226,69,47]];   // = @heat-1 .. @heat-5
const lin = c => c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
// Every face here looks along -x, so the light on it is one number.
const SHADE = (() => { const nd = 0.45 / Math.hypot(-0.45, 0.8, 0.4); return 0.74 + 0.26 * nd - 0.06 * Math.max(0, -nd); })();
function paint(out, i, t) {
  const s = Math.max(0, Math.min(1, t)) * 4, k = Math.min(3, Math.floor(s)), f = s - k, a = RAMP[k], b = RAMP[k + 1];
  for (let c = 0; c < 3; c++) out[4 * i + c] = lin((a[c] + (b[c] - a[c]) * f) / 255 * SHADE);
  out[4 * i + 3] = 1;
}
/** Flat grids at x, each from a place (u, v) in it to z and y. */
function faces(x, grids) {
  const P = [], I = [];
  for (const { nu, nv, at } of grids) {
    const b0 = P.length / 3;
    for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) { const [y, z] = at(i / nu, j / nv); P.push(x * S, y * S, z * S); }
    for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) { const a = b0 + j * (nu + 1) + i, b = a + 1, c = a + nu + 1, d = c + 1; I.push(a, b, c, b, d, c); }
  }
  const normals = new Float32Array(P.length);
  for (let i = 0; i < P.length; i += 3) normals[i] = -1;
  return { positions: new Float32Array(P), normals, indices: new Uint32Array(I) };
}
/** Half the width of a pin's section, `dx` radii from its axis: a pin is a polygon with 20 sides. */
function halfWidth(dx, r) {
  const step = Math.PI / 10, a = step * Math.floor(Math.acos(dx) / step), t = (dx - Math.cos(a)) / (Math.cos(a + step) - Math.cos(a));
  return r * ((1 - t) * Math.sin(a) + t * Math.sin(a + step));
}

defineModel(({ th, cut }, ui) => {
  const x = ui.derived(() => Math.max(-30, Math.min(28, cut()))), N = ui.derived(() => th().N);
  const [tb, H, d] = ['tb', 'H', 'd'].map(k => ui.derived(() => th().field[k]));
  // The base's section, 120 by 10, then one for each pin the plane goes through.
  const pins = ui.derived(() => {
    const out = [], pitch = 60 / N(), r = d() / 2, at = i => -30 + (i + 0.5) * pitch;
    for (let i = 0; i < N(); i++) { const dx = (x() - at(i)) / r; if (Math.abs(dx) < 1) { const hw = halfWidth(dx, r); for (let j = 0; j < N(); j++) out.push({ xp: at(i), zp: at(j), hw }); } }
    return out;
  });
  const shape = ui.derived(() => faces(x(), [{ nu: 120, nv: 10, at: (u, v) => [tb() * v, -30 + 60 * u] }, ...pins().map(p => ({ nu: 2, nv: 10, at: (u, v) => [tb() + H() * v, p.zp + p.hw * (2 * u - 1)] }))]));
  const colors = ui.derived(() => {
    const F = th().field, { lo, hi } = th().scale, X = x(), out = new Float32Array(shape().positions.length / 3 * 4);
    const side = v => 1 / (1 + Math.exp((Math.abs(v) - F.srcHalf) / 1.5)), across = (X + 30) / 60, chL = Math.cosh(F.mLc);
    const top = (x, z) => F.Tbm + F.Asp * (Math.exp(-(x * x + z * z) / (2 * F.sigma * F.sigma)) - F.gmean) + F.beta * F.dTair * ((x + 30) / 60 - 0.5);
    let n = 0;
    for (let j = 0; j <= 10; j++) for (let i = 0; i <= 120; i++) { const z = -30 + 60 * i / 120, y = F.tb * (j / 10); paint(out, n++, (top(X, z) + F.dThick * (1 - y / F.tb) * (side(X) * side(z)) - lo) / (hi - lo)); }
    for (const { xp, zp } of pins()) {
      const air = F.Ta + F.dTair * (xp + 30) / 60, foot = top(xp, zp) - air;
      for (let j = 0; j <= 10; j++) for (let i = 0; i <= 2; i++) paint(out, n++, (air + foot * Math.cosh(F.m * (F.Lc - F.H * (j / 10) / 1000)) / chL - lo) / (hi - lo));
    }
    return out;
  });
  const line = (key, points) => ui.polyline3({ key, points: () => points(x()).map(p => p.map(v => v * S)), color: '@accent' });
  const guide = way => x => [[5, 0], [12, 0], [9.5, 2.2], [12, 0], [9.5, -2.2]].map(([dx, dy]) => [x + way * dx, 46 + dy, 0]);
  const revision = () => ({ body: th().N, field: th().N, speed: th().V });
  return {
    outputs: {
      x1: x,
      clip: () => ({ revision: revision(), plane: [1, 0, 0, -x() * S], cap: { ...shape(), colors: colors() } }),
      removed: () => ({ revision: revision(), plane: [-1, 0, 0, x() === -30 ? -4 : x() * S] }),
    },
    scene: [
      // The cut plane, its frame and the handle to drag it by.
      line('cut-frame', x => [[x, -4, -38], [x, -4, 38], [x, 38, 38], [x, 38, -38], [x, -4, -38]]),
      line('cut-stem', x => [[x, 38, 0], [x, 46, 0]]),
      line('cut-guide-l', guide(-1)), line('cut-guide-r', guide(1)),
      ui.mesh3d({ key: 'cut-handle', castShadow: false, shape: 'sphere', pos: () => [x() * S, 46 * S, 0], scale: [0.62, 0.62, 0.62], color: '@accent', roughness: 0.3,
        meta: { what: 'cut plane handle', drags: 'cut (mm)' }, drag: { axis: 'x', drives: ui.input('cut'), value: cut, scale: 10, min: -30, max: 28, snap: [0] } }),
    ],
  };
});
