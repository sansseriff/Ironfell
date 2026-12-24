// The body's vertices (another model) coloured by temperature, and the air's arrows. 1 unit = 10 mm.
const RAMP = [[44,90,214],[31,176,196],[155,211,90],[246,184,58],[226,69,47]];   // = @heat-1 .. @heat-5
// sRGB to linear, by a table: 3 of these for each of some 20,000 vertices.
const LIN = Float64Array.from({ length: 4098 }, (_, i) => { const c = i / 4096; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); });
const lin = c => { const x = c * 4096, i = x | 0; return LIN[i] + (LIN[i + 1] - LIN[i]) * (x - i); };
const LIGHT = [-0.45, 0.8, 0.4], LEN = Math.hypot(...LIGHT);
const shade = (x, y, z) => { const nd = (x * LIGHT[0] + y * LIGHT[1] + z * LIGHT[2]) / LEN; return 0.74 + 0.26 * Math.max(0, nd) - 0.06 * Math.max(0, -nd); };
const SEG = 20, SIDES = Array.from({ length: SEG }, (_, k) => shade(Math.cos(2 * Math.PI * k / SEG), 0, Math.sin(2 * Math.PI * k / SEG))), TOP = shade(0, 1, 0);
const LEVELS = [0, 0.05, 0.12, 0.22, 0.36, 0.52, 0.7, 0.86, 1];

/** For each vertex of the base what does not change with the air: how far along the flow, its share of
 *  the hot spot, how deep under the top it is times its share of the source, and the light on it. */
function baseOf({ tb, sigma, srcHalf }) {
  const out = [], X = u => -30 + 60 * u, side = v => 1 / (1 + Math.exp((Math.abs(v) - srcHalf) / 1.5));
  const grid = (nu, nv, at, n) => {
    const light = shade(...n);
    for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) { const [x, y, z] = at(i / nu, j / nv); out.push((x + 30) / 60 - 0.5, Math.exp(-(x * x + z * z) / (2 * sigma * sigma)), (1 - y / tb) * side(x) * side(z), light); }
  };
  grid(48, 48, (u, v) => [X(u), tb, X(v)], [0, 1, 0]);
  grid(48, 12, (u, v) => [X(u), 0, X(v)], [0, -1, 0]);
  grid(48, 4, (u, v) => [X(u), tb * v, 30], [0, 0, 1]);
  grid(48, 4, (u, v) => [X(u), tb * v, -30], [0, 0, -1]);
  grid(48, 4, (u, v) => [30, tb * v, X(u)], [1, 0, 0]);
  grid(120, 10, (u, v) => [-30, tb * v, X(u)], [-1, 0, 0]);
  return Float64Array.from(out);
}

defineModel(({ th }, ui) => {
  const N = ui.derived(() => th().N), V = ui.derived(() => th().V), [tb, sigma, srcHalf] = ['tb', 'sigma', 'srcHalf'].map(k => ui.derived(() => th().field[k]));
  const base = ui.derived(() => baseOf({ tb: tb(), sigma: sigma(), srcHalf: srcHalf() }));
  const colors = ui.derived(() => {
    const F = th().field, { lo, hi } = th().scale, n = N(), b = base(), out = new Float32Array((b.length / 4 + n * n * (LEVELS.length * SEG + SEG + 1)) * 4);
    let at = 0, cr = 0, cg = 0, cb = 0;
    const colour = T => {
      const s = Math.max(0, Math.min(1, (T - lo) / (hi - lo))) * 4, k = Math.min(3, Math.floor(s)), f = s - k, p = RAMP[k], q = RAMP[k + 1];
      cr = (p[0] + (q[0] - p[0]) * f) / 255; cg = (p[1] + (q[1] - p[1]) * f) / 255; cb = (p[2] + (q[2] - p[2]) * f) / 255;
    };
    const put = light => { out[at] = lin(cr * light); out[at + 1] = lin(cg * light); out[at + 2] = lin(cb * light); out[at + 3] = 1; at += 4; };
    for (let i = 0; i < b.length; i += 4) { colour(F.Tbm + F.Asp * (b[i + 1] - F.gmean) + F.beta * F.dTair * b[i] + F.dThick * b[i + 2]); put(b[i + 3]); }
    // A pin cools from its foot up, the same all round.
    const pitch = 60 / n, chL = Math.cosh(F.mLc), cooling = LEVELS.map(l => Math.cosh(F.m * (F.Lc - l * F.H / 1000)) / chL);
    for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) {
      const x = -30 + (i + 0.5) * pitch, z = -30 + (j + 0.5) * pitch, along = (x + 30) / 60, air = F.Ta + F.dTair * along;
      const foot = F.Tbm + F.Asp * (Math.exp(-(x * x + z * z) / (2 * F.sigma * F.sigma)) - F.gmean) + F.beta * F.dTair * (along - 0.5) - air;
      for (const c of cooling) { colour(air + foot * c); for (const light of SIDES) put(light); }
      for (let k = 0; k <= SEG; k++) put(TOP);   // the top is as warm as the last ring
    }
    return out;
  });
  // The arrows grow with the airflow, on both sides.
  const length = () => 1 + 0.4 * V(), arrow = ui.arrow({ length, shaftRadius: 0.07, headRadius: 0.2, headLength: 0.45, segments: 12 });
  const copies = [-1.8, 0, 1.8].flatMap(z => [1.2, 2.4].flatMap(y => [
    { key: 'in-' + y + '-' + z, castShadow: false, pos: () => [-4.2 - length(), y, z], color: '@inlet', roughness: 0.4, inert: true },
    { key: 'out-' + y + '-' + z, castShadow: false, pos: [4, y, z], color: '@series-4', roughness: 0.4, inert: true },
  ]));
  return { outputs: { N, V, colors }, scene: ui.copies(arrow, copies) };
});
