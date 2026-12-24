// The nearest E24 build of a unity-gain Sallen-Key stage, and how that build answers.
const E24 = [1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1];
const E6C = [10, 15, 22, 33, 47, 68, 100, 150, 220, 330, 470], C2 = 10e-9;
const N = 361, FREQ = Array.from({ length: N }, (_, i) => Math.pow(10, 1 + 4 * i / (N - 1))), NS = 241;
function e24(r) {
  const d = Math.floor(Math.log10(r));
  let best = r, off = 1e9;
  for (const k of [d - 1, d, d + 1]) for (const e of E24) { const v = e * Math.pow(10, k), err = Math.abs(Math.log(v / r)); if (err < off) { off = err; best = v; } }
  return Number(best.toPrecision(3));
}
function response(f, f0, Q) {
  const x = f / f0, re = 1 - x * x, im = x / Q, D = re * re + im * im;
  return { db: -10 * Math.log10(D), ph: -Math.atan2(im, re) * 180 / Math.PI, gd: (1 + x * x) / D / (Q * 2 * Math.PI * f0) };
}
function stepResponse(f0, Q) {
  const z = 1 / (2 * Q), w = 2 * Math.PI * f0, tmax = 3 / f0, y = [];
  for (let i = 0; i < NS; i++) {
    const t = tmax * i / (NS - 1);
    let v;
    if (z < 0.999999) { const wd = w * Math.sqrt(1 - z * z); v = 1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + z / Math.sqrt(1 - z * z) * Math.sin(wd * t)); }
    else if (z < 1.000001) v = 1 - Math.exp(-w * t) * (1 + w * t);
    else { const r = Math.sqrt(z * z - 1), p1 = w * (-z + r), p2 = w * (-z - r); v = 1 + (p2 * Math.exp(p1 * t) - p1 * Math.exp(p2 * t)) / (p1 - p2); }
    y.push(Math.round(v * 10000) / 10000);
  }
  let top = 0, imax = 0, settle = 0;
  y.forEach((v, i) => { if (v > top) { top = v; imax = i; } });
  for (let i = NS - 1; i >= 0; i--) if (Math.abs(y[i] - 1) > 0.02) { settle = tmax * (i + 1) / (NS - 1); break; }
  return { step: { tmax, y, imax }, overshoot: Math.max(0, (top - 1) * 100), settle };
}

defineModel(({ ctl }, ui) => {
  const fc = ui.derived(() => ctl().fc), Q = ui.derived(() => ctl().Q);
  const mC = ui.derived(() => E6C.find(v => v / 10 >= 4 * Q() * Q() - 1e-9) ?? 470), m = () => mC() / 10, C1 = () => mC() * 1e-9;
  const ideal = ui.derived(() => { const S = 1 / (Q() * 2 * Math.PI * fc() * C2), disc = Math.sqrt(Math.max(0, 1 - 4 * Q() * Q() / m())); return [S / 2 * (1 + disc), S / 2 * (1 - disc)]; });
  // The parts come in steps, so what follows from them often stays as it is while a handle moves.
  const R1 = ui.derived(() => e24(ideal()[0])), R2 = ui.derived(() => e24(ideal()[1]));
  const f0b = ui.derived(() => 1 / (2 * Math.PI * Math.sqrt(R1() * R2() * C1() * C2))), Qb = ui.derived(() => Math.sqrt(m() * R1() * R2()) / (R1() + R2()));
  const curves = ui.derived(() => { const all = FREQ.map(f => response(f, f0b(), Qb())); return { mag: all.map(r => Math.round(r.db * 1000) / 1000), ph: all.map(r => Math.round(r.ph * 100) / 100) }; });
  const peak = ui.derived(() => {
    const q = Qb(), db = q > 0.7085 ? 20 * Math.log10(q / Math.sqrt(1 - 1 / (4 * q * q))) : 0;
    return db < 0.01 ? { db: 0, f: null } : { db, f: f0b() * Math.sqrt(1 - 1 / (2 * q * q)) };
  });
  const step = ui.derived(() => stepResponse(f0b(), Qb()));
  return { outputs: {
    fc, Q, C1, C2, m, R1, R2, R1i: () => ideal()[0], R2i: () => ideal()[1], f0b, Qb,
    f3: () => { const b = 2 - 1 / (Qb() * Qb()); return f0b() * Math.sqrt((b + Math.sqrt(b * b + 4)) / 2); },
    peakDb: () => peak().db, peakF: () => peak().f, gd100: () => response(100, f0b(), Qb()).gd, gd0: () => 1 / (Qb() * 2 * Math.PI * f0b()),
    mag: () => curves().mag, ph: () => curves().ph, step: () => step().step, overshoot: () => step().overshoot, settle: () => step().settle,
    capStepped: () => m() > 1, active: () => ctl().active,
  } };
});
