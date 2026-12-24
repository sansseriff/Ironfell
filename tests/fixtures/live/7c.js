const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
function card(ui, s, key, [x, y, w, h], title, sub) {
  s.push(ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }));
  if (title) s.push(text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }));
  if (sub) s.push(text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }));
}
function header(ui, s, title, second, sub) {
  s.push(text(ui, 'title', 32, 42, title, { fontSize: 26, fontWeight: 700, fill: '@ink' }));
  s.push(text(ui, 'title-2', 44 + ui.measure(title, { fontSize: 26, fontWeight: 700 }).width, 42, second, { fontSize: 26 }));
  s.push(text(ui, 'sub', 32, 74, sub, { fontSize: 13 }));
}
const minus = t => String(t).replace('-', '\u2212');
// The lens: its parameters, clamped so that surfaces never cross, with each glass's index from its
// Sellmeier coefficients and a paraxial trace. Drags bend a surface or slide a part.
const LAM = [0.4861327, 0.5875618, 0.6562725];            // F, d, C (um)
const COL = ['@line-f', '@line-d', '@line-c'];
const CATALOG = [                                          // Schott / Malitson Sellmeier coefficients (lambda in um)
  { name: 'N-BK7', B: [1.03961212, 0.231792344, 1.01046945], C: [0.00600069867, 0.0200179144, 103.560653] },
  { name: 'N-K5', B: [1.08511833, 0.199562005, 0.930511663], C: [0.00661099503, 0.024110866, 111.982777] },
  { name: 'N-BAK4', B: [1.28834642, 0.132817724, 0.945395373], C: [0.00779980626, 0.0315631177, 105.965875] },
  { name: 'N-SK16', B: [1.34317774, 0.241144399, 0.994317969], C: [0.00704687339, 0.0229005, 92.7508526] },
  { name: 'F2', B: [1.34533359, 0.209073176, 0.937357162], C: [0.00997743871, 0.0470450767, 111.886764] },
  { name: 'N-SF5', B: [1.52481889, 0.187085527, 1.42729015], C: [0.011254756, 0.0588995392, 129.141675] },
  { name: 'N-SF6', B: [1.77931763, 0.338149866, 2.08734474], C: [0.0133714182, 0.0617533621, 174.01759] },
  { name: 'N-SF11', B: [1.73759695, 0.313747346, 1.89878101], C: [0.013188707, 0.0623068142, 155.23629] },
  { name: 'Fused silica', B: [0.6961663, 0.4079426, 0.8974794], C: [0.004679148, 0.01351206, 97.934] },
];
const DEFAULTS = { z1: 30, R1: 50.3, t1: 6, R2: -53.3, gap: 1, R3: -51.4, t2: 3, R4: -230.8, back: 92.88, g1: 0, g2: 5 };
function sellmeier(g, l) { const L2 = l * l; let s = 1; for (let i = 0; i < 3; i++) s += g.B[i] * L2 / (L2 - g.C[i]); return Math.sqrt(s); }
const H = 13, S = 9.2, X0 = 72, Y0 = 352, ZMAX = 158;
const MIN_GAP = 0.3, MIN_EDGE = 0.8, MIN_CT = 0.5, SAG_MAX = 0.6 * H;
const px = (z, y) => [X0 + z * S, Y0 - y * S];
const sagAt = (c, y) => c * y * y / (1 + Math.sqrt(Math.max(0, 1 - c * c * y * y)));
const curvOfSag = s => 2 * s / (s * s + H * H);
const C_MAX = curvOfSag(SAG_MAX);
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const num = (v, d) => (typeof v === 'number' && Number.isFinite(v)) ? v : d;
const r2 = v => Math.round(v * 100) / 100;
const wrap = (i, n) => ((Math.round(i) % n) + n) % n;

// everything derived from the parameters, shared by run and the drag actions
function geom(p) {
  const notes = [];
  const g = [CATALOG[wrap(num(p.g1, 0), CATALOG.length)], CATALOG[wrap(num(p.g2, 5), CATALOG.length)]];
  const R = [p.R1, p.R2, p.R3, p.R4].map((r, i) => num(r, DEFAULTS['R' + (i + 1)]));
  const c = R.map((r, i) => {
    if (r === 0 || Math.abs(r) > 1e6) return 0;                       // 0 means flat
    const cc = 1 / r;
    if (Math.abs(cc) > C_MAX) { notes.push('R' + (i + 1) + ' limited to ' + (Math.sign(cc) / C_MAX).toFixed(1) + ' mm (aperture ' + 2 * H + ' mm)'); return Math.sign(cc) * C_MAX; }
    return cc;
  });
  const s = c.map(cc => sagAt(cc, H));
  const t1 = Math.max(num(p.t1, 6), s[0] - s[1] + MIN_EDGE, MIN_CT);
  if (t1 > num(p.t1, 6) + 1e-9) notes.push('lens 1 thickness raised to ' + t1.toFixed(2) + ' mm (edge ≥ ' + MIN_EDGE + ' mm)');
  const t2 = Math.max(num(p.t2, 3), s[2] - s[3] + MIN_EDGE, MIN_CT);
  if (t2 > num(p.t2, 3) + 1e-9) notes.push('lens 2 thickness raised to ' + t2.toFixed(2) + ' mm (edge ≥ ' + MIN_EDGE + ' mm)');
  let worst = Infinity;
  for (let k = 0; k <= 40; k++) { const y = H * k / 40; worst = Math.min(worst, sagAt(c[2], y) - sagAt(c[1], y)); }
  const gapMin = MIN_GAP - worst;
  const gap = Math.max(num(p.gap, 1), gapMin);
  if (gap > num(p.gap, 1) + 1e-9) notes.push('air gap raised to ' + gap.toFixed(2) + ' mm (surfaces would touch)');
  const z1 = clamp(num(p.z1, 30), 2, 120);
  const zs = [z1, z1 + t1, z1 + t1 + gap, z1 + t1 + gap + t2];
  const back = clamp(num(p.back, 90), 0.5, Math.max(0.5, ZMAX - zs[3]));
  if (Math.abs(back - num(p.back, 90)) > 1e-9) notes.push('detector distance limited to ' + back.toFixed(2) + ' mm (bench end)');
  const detZ = zs[3] + back;
  const nG = g.map(gl => LAM.map(l => sellmeier(gl, l)));
  const air = [1, 1, 1];
  const surfaces = [
    { z: zs[0], c: c[0], h: H, n: nG[0], glass: g[0] }, { z: zs[1], c: c[1], h: H, n: air },
    { z: zs[2], c: c[2], h: H, n: nG[1], glass: g[1] }, { z: zs[3], c: c[3], h: H, n: air },
  ];
  const par = LAM.map((_, li) => {
    let y = 1, nu = 0, n = 1;
    for (let i = 0; i < 4; i++) {
      const n2 = surfaces[i].n[li];
      nu -= y * surfaces[i].c * (n2 - n); n = n2;
      if (i < 3) y += (zs[i + 1] - zs[i]) * nu / n2;
    }
    return Math.abs(nu) < 1e-12 ? { efl: Infinity, bfl: Infinity } : { efl: -1 / nu, bfl: -y / nu };
  });
  // rim-sag drag limits for each surface
  const sagLo = [], sagHi = [];
  for (let i = 0; i < 4; i++) {
    let lo = -SAG_MAX, hi = SAG_MAX;
    if (i === 0) hi = Math.min(hi, t1 + s[1] - MIN_EDGE);
    if (i === 1) { lo = Math.max(lo, s[0] - t1 + MIN_EDGE); hi = Math.min(hi, zs[2] + s[2] - zs[1] - MIN_GAP); }
    if (i === 2) { lo = Math.max(lo, zs[1] + s[1] - zs[2] + MIN_GAP); hi = Math.min(hi, t2 + s[3] - MIN_EDGE); }
    if (i === 3) lo = Math.max(lo, s[2] - t2 + MIN_EDGE);
    sagLo.push(lo); sagHi.push(Math.max(lo, hi));
  }
  return { g, c, s, zs, t1, t2, gap, gapMin, z1, back, detZ, surfaces, par, parZ: par.map(q => zs[3] + q.bfl), sagLo, sagHi, notes };
}

const mm = v => Number.isFinite(v) ? minus(v.toFixed(1)) : 'flat';
defineModel((inputs, ui) => {
  const G = ui.derived(() => geom(Object.fromEntries(Object.keys(DEFAULTS).map(k => [k, inputs[k]()]))));
  // Where a stroke began. The inputs an action sees are still those it began with.
  const from = ui.state(null);
  const slide = set => ({ points, phase }) => {
    if (!points?.length) return;
    const x0 = from() ?? points[0][0];
    from.set(phase === 'move' ? x0 : null);
    return { set: set(G(), (points.at(-1)[0] - x0) / S) };
  };
  const rim = i => ({ points }) => {
    if (!points?.length) return;
    const g = G(), sg = clamp((points.at(-1)[0] - X0) / S - g.zs[i], g.sagLo[i], g.sagHi[i]);
    return { set: { ['R' + (i + 1)]: Math.abs(sg) * S < 4 ? 0 : r2((sg * sg + H * H) / (2 * sg)) } };     // snaps flat near the vertex
  };
  const s = [];
  header(ui, s, 'Achromatic doublet', 'Real ray trace', 'Two air-spaced elements  ·  exact Snell refraction at every surface  ·  Schott dispersion  ·  F 486 nm, d 588 nm, C 656 nm');
  card(ui, s, 'bench-card', [32, 100, 1536, 452], 'Bench', 'Drag a rim handle to bend that surface, a lens or the detector to slide it');
  const [ax0, ay] = px(0, 0), [ax1] = px(ZMAX, 0), ry = Y0 + 168;
  s.push(ui.line({ key: 'axis', x1: ax0, y1: ay, x2: ax1, y2: ay, stroke: '@axis', strokeDasharray: '8 4 2 4', inert: true }));
  s.push(ui.line({ key: 'ruler', x1: ax0, y1: ry, x2: ax1, y2: ry, stroke: '@axis', inert: true }));
  for (let z = 0; z <= ZMAX; z += 10) {
    const [x] = px(z, 0);
    s.push(ui.line({ key: 'tick' + z, x1: x, y1: ry, x2: x, y2: ry - (z % 50 ? 4 : 8), stroke: '@axis', inert: true }));
    if (z % 20 === 0) s.push(text(ui, 'tick-label' + z, x, ry + 13, z ? String(z) : '0 mm', { fontSize: 11, textAnchor: 'middle' }));
  }
  [['lens1', 0, '@glass-1', 'Lens 1'], ['lens2', 2, '@glass-2', 'Lens 2']].forEach(([key, i, colour, label], k) => {
    const outline = () => {
      const { zs, c } = G(), points = [], N = 32;
      for (const [j, up] of [[i, 1], [i + 1, -1]]) for (let q = 0; q <= N; q++) { const y = up * H * (2 * q / N - 1); points.push(px(zs[j] + sagAt(c[j], y), y)); }
      return points;
    };
    s.push(ui.polyline({ key, points: outline, closed: true, fill: colour, stroke: '@accent', strokeWidth: 1.5, opacity: 0.55, drag: { action: key } }));
    s.push(text(ui, key + '-label', () => px((G().zs[i] + G().zs[i + 1]) / 2, 0)[0], px(0, k ? -H - 3.4 : H + 3.4)[1], () => label + ', ' + G().g[k].name, { fontWeight: 600, fill: '@ink-2', textAnchor: 'middle' }));
  });
  for (let i = 0; i < 4; i++) {
    const top = i < 2, hy = px(0, top ? H : -H)[1], hx = () => px(G().zs[i] + G().s[i], 0)[0], side = i % 2 ? 1 : -1;
    s.push(ui.circle({ key: 'rim' + i, cx: hx, cy: hy, r: 6.5, fill: '@surface', stroke: '@accent', strokeWidth: 3, drag: { action: 'rim' + i } }));
    s.push(text(ui, 'rim-label' + i, () => hx() + side * 13, hy + (top ? -4 : 4), () => 'R' + (i + 1) + '  ' + mm(G().c[i] ? 1 / G().c[i] : Infinity), { fontWeight: 600, fill: '@accent', textAnchor: i % 2 ? 'start' : 'end' }));
  }
  const dx = () => px(G().detZ, 0)[0], d0 = px(0, 12)[1], d1 = px(0, -12)[1];
  s.push(ui.rect({ key: 'detector', x: () => dx() - 1, y: d0, width: 9, height: d1 - d0, rx: 3, fill: '@accent-soft', stroke: '@accent', strokeWidth: 2,
    drag: () => ({ axis: 'x', drives: ui.input('back'), value: G().back, scale: 1 / S, min: 0.5, max: ZMAX - G().zs[3], snap: G().parZ.filter(Number.isFinite).map(z => z - G().zs[3]) }) }));
  s.push(text(ui, 'detector-label', () => dx() + 3, d0 - 14, () => 'Detector, ' + G().detZ.toFixed(2) + ' mm', { fontWeight: 600, fill: '@ink-2', textAnchor: 'middle' }));
  s.push(ui.when(() => G().notes.length, () => text(ui, 'notes', 56, ry - 28, () => G().notes.join('  ·  '), { fontWeight: 600, fill: '@warning' })));
  return {
    scene: s,
    outputs: {
      sags: () => G().s, sagLo: () => G().sagLo, sagHi: () => G().sagHi, surfaces: () => G().surfaces, lam: LAM, colors: COL, S, X0, Y0, H, ZMAX,
      detZ: () => G().detZ, parZ: () => G().parZ, efl: () => G().par[1].efl, bfl: () => Math.round(G().par[1].bfl * 100) / 100,
    },
    actions: {
      // lens 1 moves alone: the gap to lens 2 takes up the change
      lens1: slide((g, by) => { const dz = clamp(by, 2 - g.z1, Math.min(120 - g.z1, g.gap - g.gapMin)); return { z1: r2(g.z1 + dz), gap: r2(g.gap - dz) }; }),
      // lens 2 moves alone: the gap grows, the detector stays put
      lens2: slide((g, by) => { const dz = clamp(by, g.gapMin - g.gap, Math.min(g.back - 0.5, ZMAX - 20 - g.zs[3])); return { gap: r2(g.gap + dz), back: r2(g.back - dz) }; }),
      rim0: rim(0), rim1: rim(1), rim2: rim(2), rim3: rim(3),
      reset: () => ({ set: { ...DEFAULTS, D: 16, field: 1.5 } }),
    },
  };
});
