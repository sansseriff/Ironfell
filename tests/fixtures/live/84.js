const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
function card(ui, s, key, [x, y, w, h], title, sub) {
  s.push(ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }));
  if (title) s.push(text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }));
  if (sub) s.push(text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }));
}
// Where each colour focuses on axis: best focus of real rays, and the paraxial focus.
const RINGS = 6;
function sell(g, l) { const L2 = l * l; let s = 1; for (let i = 0; i < 3; i++) s += g.B[i] * L2 / (L2 - g.C[i]); return Math.sqrt(s); }
function exitRay(P, D, surfs, ns) {
  let n = 1;
  for (let i = 0; i < surfs.length; i++) {
    const q = surfs[i], x = P[0], y = P[1], z = P[2] - q.z;
    const F = q.c * (x * x + y * y + z * z) - 2 * z, G = D[2] - q.c * (x * D[0] + y * D[1] + z * D[2]);
    const disc = G * G - q.c * F; if (disc < 0) return null;
    const t = F / (G + Math.sqrt(disc));
    P = [x + t * D[0], y + t * D[1], q.z + z + t * D[2]];
    if (P[0] * P[0] + P[1] * P[1] > q.h * q.h) return null;
    const N = [-q.c * P[0], -q.c * P[1], 1 - q.c * (P[2] - q.z)];
    const mu = n / ns[i], ci = D[0] * N[0] + D[1] * N[1] + D[2] * N[2], k = 1 - mu * mu * (1 - ci * ci);
    if (k < 0) return null;
    const gg = Math.sqrt(k) - mu * ci;
    D = [mu * D[0] + gg * N[0], mu * D[1] + gg * N[1], mu * D[2] + gg * N[2]]; n = ns[i];
  }
  return [P, D];
}
function focusAt(rx, D, lamNm) {
  const l = lamNm / 1000, S = rx.surfaces;
  const ns = S.map(q => q.glass ? sell(q.glass, l) : 1);
  // paraxial ynu
  let y = 1, nu = 0, n = 1;
  for (let i = 0; i < 4; i++) { nu -= y * S[i].c * (ns[i] - n); n = ns[i]; if (i < 3) y += (S[i + 1].z - S[i].z) * nu / ns[i]; }
  const par = S[3].z - y / nu;
  // real rays, on axis, hexapolar pupil
  const rows = [], a = D / 2;
  for (let r = 0; r <= RINGS; r++) { const m = r ? 6 * r : 1, e = exitRay([0, a * r / RINGS, 0], [0, 0, 1], S, ns); if (!e) continue;
    const [P, Dv] = e, by = Dv[1] / Dv[2]; rows.push([P[1] - P[2] * by, by, m]); }
  let ab = 0, bb = 0; for (const [p, q, m] of rows) { ab += m * p * q; bb += m * q * q; }
  return { real: -ab / bb, par };
}

defineModel(({ rx, D }, ui) => {
  const s = [], [x, y, w, h] = [402, 572, 400, 396], xs = [];
  for (let l = 450; l <= 700; l += 5) xs.push(l);
  const ref = ui.derived(() => focusAt(rx(), D(), 587.5618).real);
  const curves = ui.derived(() => { const q = xs.map(l => focusAt(rx(), D(), l)); return { real: q.map(v => (v.real - ref()) * 1000), par: q.map(v => (v.par - ref()) * 1000) }; });
  const span = ui.derived(() => { const all = curves().real.concat(curves().par, 40, -40); return [Math.min(...all) * 1.1, Math.max(...all) * 1.1]; });
  card(ui, s, 'shift-card', [x, y, w, h], 'Focus against colour', 'A doublet brings two colours together');
  const a = ui.plot({ key: 'shift', box: [x + 60, y + 118, w - 84, h - 176],
    x: { domain: [450, 700], step: 50, label: 'wavelength, nm' }, y: { domain: span, count: 4, label: 'shift from d focus, µm' } });
  s.push(...a.grid);
  const lx = x + w - 200;
  [['real rays', '@ink', null], ['paraxial', '@muted', '5 4']].forEach(([label, stroke, dash], i) => {
    s.push(ui.line({ key: 'key' + i, x1: lx + i * 96, y1: y + 106, x2: lx + 18 + i * 96, y2: y + 106, stroke, strokeWidth: 2.5, strokeDasharray: dash, inert: true }), text(ui, 'key-label' + i, lx + 24 + i * 96, y + 106, label, { fill: '@ink-2' }));
  });
  s.push(a.curve('paraxial', xs, () => curves().par, { stroke: '@muted', strokeWidth: 2, strokeDasharray: '5 4' }), a.curve('real', xs, () => curves().real, { stroke: '@ink' }));
  const detector = () => (rx().detZ - ref()) * 1000;
  s.push(ui.when(() => detector() > span()[0] && detector() < span()[1], () => [
    a.reference('detector', 'y', detector, { stroke: '@accent', strokeWidth: 1.5, strokeDasharray: '3 3', inert: true }),
    text(ui, 'detector-label', x + w - 26, () => a.Y(detector()) - 9, 'detector', { fontSize: 11, fill: '@accent', textAnchor: 'end' }),
  ]));
  [486.1327, 587.5618, 656.2725].forEach((l, i) => {
    const v = ui.derived(() => (focusAt(rx(), D(), l).real - ref()) * 1000);
    s.push(ui.circle({ key: 'line' + i, cx: () => a.X(l), cy: () => a.Y(v()), r: 5.5, fill: () => rx().colors[i], stroke: '@surface', strokeWidth: 2, inert: true }), text(ui, 'line-label' + i, () => a.X(l), () => a.Y(v()) - 15, 'FdC'[i], { fontWeight: 650, fill: () => rx().colors[i], textAnchor: 'middle' }));
  });
  return { scene: s };
});
