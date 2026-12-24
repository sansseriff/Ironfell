const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
const card = (ui, key, [x, y, w, h], title, sub) => [
  ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
  title && text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }),
  sub && text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }),
];
const L = 128, N = L * L, KEEP = 400, PX = 5.5, X0 = 56, Y0 = 172, BRUSH = 2;
const TC = 2 / Math.log(1 + Math.SQRT2);
function random(rng) { // xorshift32, 0 to 1
  let x = rng.seed; x ^= x << 13; x ^= x >>> 17; x ^= x << 5; rng.seed = x >>> 0;
  return rng.seed / 4294967296;
}
function fill(s, rng, how) {
  for (let i = 0; i < N; i++) s[i] = how === 'up' ? 1 : random(rng) < 0.5 ? 1 : -1;
  return s;
}
function measure(s, h) {
  let bonds = 0, up = 0;
  for (let y = 0; y < L; y++) for (let x = 0; x < L; x++) {
    const v = s[y * L + x];
    bonds += v * (s[y * L + (x + 1) % L] + s[((y + 1) % L) * L + x]); up += v;
  }
  return { m: up / N, e: (-bonds - h * up) / N };
}
function sweep(s, rng, T, h) { // Metropolis: N random single flips
  const w = new Float64Array(10);
  for (let a = 0; a < 2; a++) for (let k = 0; k < 5; k++) {
    const dE = 2 * (a ? 1 : -1) * (2 * k - 4 + h);
    w[a * 5 + k] = dE <= 0 ? 1 : Math.exp(-dE / T);
  }
  for (let n = 0; n < N; n++) {
    const i = (random(rng) * N) | 0, x = i % L, y = (i - x) / L, v = s[i];
    const near = s[y * L + (x + 1) % L] + s[y * L + (x + L - 1) % L] + s[((y + 1) % L) * L + x] + s[((y + L - 1) % L) * L + x];
    const p = w[(v > 0 ? 5 : 0) + ((near + 4) >> 1)];
    if (p >= 1 || random(rng) < p) s[i] = -v;
  }
}
// The temperature scan: settle, then measure, at each of 21 temperatures, carrying the lattice upward.
const SCAN = { from: 1.5, to: 3.5, n: 21, settle: 300, measure: 900, perFrame: 20 };
const scanT = i => SCAN.from + (SCAN.to - SCAN.from) * i / (SCAN.n - 1);
function scanStep(q, r) { // one sweep's measurement into the scan
  const a = Math.abs(r.m), k = q.k + 1;
  if (q.settling) return k >= SCAN.settle ? { ...q, settling: false, k: 0, sum: [0, 0, 0, 0] } : { ...q, k };
  const sum = [r.e, r.e * r.e, a, a * a].map((v, i) => q.sum[i] + v);
  if (k < SCAN.measure) return { ...q, k, sum };
  const [e, e2, m, m2] = sum.map(v => v / k), i = q.i + 1;
  const found = { Ts: [...q.Ts, q.T], C: [...q.C, N * Math.max(0, e2 - e * e) / (q.T * q.T)], chi: [...q.chi, N * Math.max(0, m2 - m * m) / q.T] };
  return i >= SCAN.n ? { ...q, ...found, sum, k, i, on: false } : { ...q, ...found, sum, k: 0, i, T: scanT(i), settling: true };
}
function paint(s, last, points, v) {
  for (const [x, y] of points) {
    const from = last || [x, y], n = Math.max(1, Math.ceil(Math.hypot(x - from[0], y - from[1]) / PX));
    for (let k = 1; k <= n; k++) {
      const cx = Math.floor((from[0] + (x - from[0]) * k / n - X0) / PX), cy = Math.floor((from[1] + (y - from[1]) * k / n - Y0) / PX);
      for (let dy = -BRUSH; dy <= BRUSH; dy++) for (let dx = -BRUSH; dx <= BRUSH; dx++)
        if (dx * dx + dy * dy <= BRUSH * BRUSH + 1) s[((cy + dy + L) % L) * L + (cx + dx + L) % L] = v;
    }
    last = [x, y];
  }
  return last;
}
// Onsager's exact magnetisation and energy, with no field on an infinite lattice.
function ellipticK(k) { let a = 1, b = Math.sqrt(1 - k * k); for (let i = 0; i < 30; i++) [a, b] = [(a + b) / 2, Math.sqrt(a * b)]; return Math.PI / (2 * a); }
const exactM = T => T >= TC ? 0 : Math.pow(1 - Math.pow(Math.sinh(2 / T), -4), 1 / 8);
function exactE(T) {
  const K = 2 / T, k = 2 * Math.sinh(K) / Math.cosh(K) ** 2, t = Math.tanh(K);
  return -(1 / t) * (1 + (2 / Math.PI) * (2 * t * t - 1) * ellipticK(Math.min(k, 1 - 1e-12)));
}
const EMPTY = { sweep: 0, xs: [], ms: [], es: [] };
defineModel(({ T, h, running }, ui) => {
  const rng0 = { seed: 2463534242 };
  const spins = ui.buffer(fill(new Int8Array(N), rng0, 'random')), seed = ui.state(rng0.seed), history = ui.state(EMPTY), scan = ui.state(null), last = ui.state(null);
  const fresh = how => { // a new lattice, all up or at random
    const rng = { seed: seed() };
    spins.edit(s => fill(s, rng, how));
    seed.set(rng.seed); history.set(EMPTY);
  };
  const advance = (sweeps, T, each) => {
    const rng = { seed: seed() };
    let n = history().sweep, r;
    spins.edit(s => { for (let f = 0; f < sweeps; f++) { sweep(s, rng, T(), h()); n++; r = measure(s, h()); if (each && each(r) === false) break; } });
    const { xs, ms, es } = history(), add = (a, v) => [...a, v].slice(-KEEP);
    seed.set(rng.seed); history.set({ sweep: n, xs: add(xs, n), ms: add(ms, r.m), es: add(es, r.e) });
  };
  const scanning = ui.derived(() => !!scan()?.on && T() === scan().held);
  ui.tick(() => {
    if (!scanning()) {
      if (scan()?.on) scan.update(q => ({ ...q, on: false })); // the slider took over
      return advance(1, T);
    }
    let q = scan();
    advance(SCAN.perFrame, () => q.T, r => (q = scanStep(q, r)).on);
    scan.set(q);
  }, { while: running });

  const now = () => scanning() ? scan().T : T(), ordered = () => now() < TC;
  const measured = ui.derived(() => measure(spins(), h())), exact = () => Math.abs(h()) < 1e-9;
  const fy = Y0 + L * PX + 34, right = X0 + L * PX, bold = { fontSize: 12, fontWeight: 600 };
  const chip = ui.derived(() => {
    const q = scan();
    return scanning() ? 'Scan ' + (q.i + 1) + ' of ' + SCAN.n + ', T = ' + q.T.toFixed(1) + ', ' + (q.settling ? 'settling' : 'measuring') : ordered() ? 'Below Tc: domains grow and order' : 'Above Tc: disordered';
  });
  const cw = ui.derived(() => ui.measure(chip(), bold).width + 28);
  return {
    outputs: {
      now, scanning, h, Tc: TC, m: () => measured().m, e: () => measured().e,
      sweep: () => history().sweep, xs: () => history().xs, ms: () => history().ms, es: () => history().es,
      exactM: () => exact() ? exactM(now()) : null, exactE: () => exact() ? exactE(now()) : null,
      scan: () => { const q = scan(); return q && { Ts: q.Ts, C: q.C, chi: q.chi, T: q.T }; },
      play: () => running() ? 'Pause' : 'Play', scanLabel: () => scanning() ? 'Stop scan' : 'Scan T from 1.5 to 3.5',
    },
    actions: {
      hot() { fresh('random'); },
      cold() { fresh('up'); },
      quench() { fresh('random'); return { set: { T: 1.5, running: true } }; },
      scan() {
        if (scanning()) return scan.update(q => ({ ...q, on: false }));
        fresh('up');
        scan.set({ on: true, i: 0, k: 0, T: SCAN.from, held: SCAN.from, settling: true, sum: [0, 0, 0, 0], Ts: [], C: [], chi: [] });
        return { set: { T: SCAN.from, running: true } };
      },
      toggle() { return { set: { running: !running() } }; },
      paint({ phase, points = [], shift }) {
        if (phase === 'move' || (phase === 'end' && !last())) spins.edit(s => last.set(paint(s, last(), points, shift ? -1 : 1)));
        if (phase !== 'move') last.set(null);
      },
    },
    scene: [
      card(ui, 'lattice-card', [32, 100, 752, 868], 'Lattice', 'Drag to paint spins up. Hold Shift to paint them down.'),
      ui.raster({ key: 'lattice', x: X0, y: Y0, width: L * PX, height: L * PX, cols: L, rows: L, values: spins, palette: ['@spin-down', '@spin-up'], lo: -1, hi: 1, drag: { action: 'paint' } }),
      [['up', '@spin-up', 'spin up'], ['down', '@spin-down', 'spin down']].map(([k, c, label], i) => [
        ui.rect({ key: 'key-' + k, x: X0 + i * 90, y: fy - 7, width: 14, height: 14, rx: 3, fill: c, stroke: '@axis', inert: true }),
        text(ui, 'key-' + k + '-label', X0 + 22 + i * 90, fy, label, { fill: '@ink-2' }),
      ]),
      ui.rect({ key: 'chip', x: () => right - cw(), y: fy - 13, width: cw, height: 26, rx: 13, fill: () => ordered() ? '@accent-soft' : '@warning-soft', inert: true }),
      text(ui, 'chip-label', () => right - cw() + 14, fy + 0.5, chip, { fontWeight: 600, fill: () => ordered() ? '@accent' : '@warning' }),
    ],
  };
});
