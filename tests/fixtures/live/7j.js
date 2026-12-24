// Exact real-ray trace (3D, Snell's law in vector form) through the spherical surfaces to the detector plane.
const RINGS = 7, FAN = 11;
function traceRay(P, D, surfs, li, record) {
  const pts = record ? [[P[2], P[1], P[0]]] : null;
  let n = 1;
  for (const q of surfs) {
    const x = P[0], y = P[1], z = P[2] - q.z;
    const F = q.c * (x * x + y * y + z * z) - 2 * z;
    const G = D[2] - q.c * (x * D[0] + y * D[1] + z * D[2]);
    const disc = G * G - q.c * F;
    if (disc < 0) return { ok: false, pts };
    const t = F / (G + Math.sqrt(disc));
    P = [x + t * D[0], y + t * D[1], q.z + z + t * D[2]];
    if (P[0] * P[0] + P[1] * P[1] > q.h * q.h) { if (record) pts.push([P[2], P[1], P[0]]); return { ok: false, pts }; }
    if (record) pts.push([P[2], P[1], P[0]]);
    const zl = P[2] - q.z;
    const N = [-q.c * P[0], -q.c * P[1], 1 - q.c * zl];          // unit normal
    const n2 = q.n[li], mu = n / n2;
    const ci = D[0] * N[0] + D[1] * N[1] + D[2] * N[2];
    const k = 1 - mu * mu * (1 - ci * ci);
    if (k < 0) return { ok: false, pts, tir: true };
    const g = Math.sqrt(k) - mu * ci;
    D = [mu * D[0] + g * N[0], mu * D[1] + g * N[1], mu * D[2] + g * N[2]];
    n = n2;
  }
  return { ok: true, pts, P, D };
}
const toPlane = (P, D, z) => { const t = (z - P[2]) / D[2]; return [P[0] + t * D[0], P[1] + t * D[1]]; };

function traceAll(rx, Dmm, fieldDeg) {
  const th = fieldDeg * Math.PI / 180, a = Dmm / 2, z1 = rx.surfaces[0].z;
  const dir = [0, Math.sin(th), Math.cos(th)];
  const start = (pxp, pyp) => [pxp, pyp - Math.tan(th) * z1, 0];   // aimed so the beam is centred on S1 (stop)
  const exits = [[], [], []]; let lost = 0, total = 0;
  for (let li = 0; li < 3; li++) for (let r = 0; r <= RINGS; r++) {
    const m = r ? 6 * r : 1;
    for (let k = 0; k < m; k++) {
      const ph = 2 * Math.PI * k / m, rr = a * r / RINGS;
      const res = traceRay(start(rr * Math.sin(ph), rr * Math.cos(ph)), dir, rx.surfaces, li, false);
      total++;
      if (res.ok) exits[li].push([res.P, res.D]); else lost++;
    }
  }
  return { exits, lost, total, th, a, dir, start };
}

function bestFocus(exits, zLo, zHi) {
  // x(z) = A + z B per ray; polychromatic RMS^2 about the centroid is quadratic in z
  const rows = [];
  for (const L of exits) for (const [P, D] of L) {
    const bx = D[0] / D[2], by = D[1] / D[2];
    rows.push([P[0] - P[2] * bx, bx, P[1] - P[2] * by, by]);
  }
  if (rows.length < 2) return null;
  const m = [0, 1, 2, 3].map(j => rows.reduce((s, o) => s + o[j], 0) / rows.length);
  let ab = 0, bb = 0;
  for (const o of rows) for (const [i, j] of [[0, 1], [2, 3]]) { ab += (o[i] - m[i]) * (o[j] - m[j]); bb += (o[j] - m[j]) ** 2; }
  return Math.min(zHi, Math.max(zLo, -ab / bb));
}


// best detector z (closed form, RMS^2 is quadratic in z) and the RMS there, um
function focusFit(exits, zLo, zHi) {
  const rows = [];
  for (const L of exits) for (const [P, D] of L) { const bx = D[0] / D[2], by = D[1] / D[2]; rows.push([P[0] - P[2] * bx, bx, P[1] - P[2] * by, by]); }
  if (rows.length < 2) return null;
  const N = rows.length, m = [0, 1, 2, 3].map(j => rows.reduce((s, o) => s + o[j], 0) / N);
  let aa = 0, ab = 0, bb = 0;
  for (const o of rows) for (const [i, j] of [[0, 1], [2, 3]]) { const A = o[i] - m[i], B = o[j] - m[j]; aa += A * A; ab += A * B; bb += B * B; }
  const z = Math.min(zHi, Math.max(zLo, -ab / bb));
  return { z, rms: Math.sqrt(Math.max(0, (aa + 2 * z * ab + z * z * bb) / N)) * 1000 };
}

defineModel(({ rx, D, field }, ui) => {
  const now = () => [rx(), D(), field()];
  const t = ui.derived(() => traceAll(...now()));
  const spot = ui.derived(() => {
    const R = rx(), spots = t().exits.map(L => L.map(([P, Dv]) => toPlane(P, Dv, R.detZ))), all = spots.flat(), n = all.length || 1;
    const cx = all.reduce((q, p) => q + p[0], 0) / n, cy = all.reduce((q, p) => q + p[1], 0) / n;
    const rms = L => L.length ? Math.sqrt(L.reduce((q, p) => q + (p[0] - cx) ** 2 + (p[1] - cy) ** 2, 0) / L.length) * 1000 : 0;
    return { spots, cx, cy, rms: rms(all), each: spots.map(rms) };
  });
  const fno = () => Math.abs(rx().efl / D());
  const scene = [], rays = [];
  for (const li of [2, 0, 1]) {
    for (let k = 0; k < FAN; k++) {
      const ray = ui.derived(() => {
        const T = t(), R = rx(), res = traceRay(T.start(0, -T.a + 2 * T.a * k / (FAN - 1)), T.dir, R.surfaces, li, true), points = res.pts.slice();
        if (res.ok) points.push([R.detZ, toPlane(res.P, res.D, R.detZ)[1]]);
        return { ok: res.ok, points: points.map(([z, y]) => [R.X0 + z * R.S, R.Y0 - y * R.S]) };
      });
      scene.push(ui.polyline({ key: 'ray' + li + '-' + k, points: () => ray().points, stroke: () => rx().colors[li], strokeWidth: 1.25, opacity: () => ray().ok ? 0.6 : 0.3, strokeDasharray: () => ray().ok ? undefined : '3 3', inert: true }));
    }
    // The same bundle around the axis, for the 3D view: rings at none, half and all of the aperture.
    for (const [ring, m] of [[0, 1], [0.5, 6], [1, 12]]) for (let k = 0; k < m; k++) rays.push(ui.derived(() => {
      const T = t(), R = rx(), a = 2 * Math.PI * (k + li / 3) / m, r = T.a * ring, res = traceRay(T.start(r * Math.sin(a), r * Math.cos(a)), T.dir, R.surfaces, li, true), points = res.pts.slice();
      if (res.ok) { const e = toPlane(res.P, res.D, R.detZ); points.push([R.detZ, e[1], e[0]]); }
      return { key: li + '-' + ring + '-' + k, li, points: points.map(p => p.map(v => Math.round(v * 1000) / 1000)) };
    }));
  }
  return {
    scene,
    outputs: {
      spots: () => spot().spots, cx: () => spot().cx, cy: () => spot().cy, rms: () => spot().rms, each: () => spot().each, fno, airy: () => 1.22 * rx().lam[1] * fno(),
      zBest: () => bestFocus(t().exits, rx().surfaces[3].z + 0.5, rx().ZMAX), lost: () => t().lost, total: () => t().total, rays: () => rays.map(r => r()),
    },
    actions: {
      focus() {
        const [rx, D, field] = now();
        const t = traceAll(rx, D, field);
        const z = bestFocus(t.exits, rx.surfaces[3].z + 0.5, rx.ZMAX);
        if (z == null) return {};
        return { set: { back: Math.round((z - rx.surfaces[3].z) * 100) / 100 } };
      },
      // bend S4 (rear of lens 2) and refocus the detector to minimise the polychromatic RMS at the current beam and field
      optimize() {
        const [rx, D, field] = now();
        const H = rx.H, lo = rx.sagLo[3], hi = rx.sagHi[3];
        const zLo = rx.surfaces[3].z + 0.5, zHi = rx.ZMAX;
        const base = traceAll(rx, D, field);
        const evalS = s => {
          const c = 2 * s / (s * s + H * H);
          const t = traceAll({ ...rx, surfaces: rx.surfaces.map((q, i) => i === 3 ? { ...q, c } : q) }, D, field);
          if (t.lost > base.lost) return { s, rms: Infinity };
          const f = focusFit(t.exits, zLo, zHi);
          return f ? { s, z: f.z, rms: f.rms } : { s, rms: Infinity };
        };
        let best = evalS(rx.sags[3]);
        const n = 80, step = (hi - lo) / n;
        for (let k = 0; k <= n; k++) { const r = evalS(lo + step * k); if (r.rms < best.rms) best = r; }
        let a = Math.max(lo, best.s - step), b = Math.min(hi, best.s + step);
        const g = (Math.sqrt(5) - 1) / 2;
        for (let it = 0; it < 40; it++) {
          const x1 = b - g * (b - a), x2 = a + g * (b - a);
          const r1 = evalS(x1), r2 = evalS(x2);
          if (r1.rms < r2.rms) { b = x2; if (r1.rms < best.rms) best = r1; } else { a = x1; if (r2.rms < best.rms) best = r2; }
        }
        if (!Number.isFinite(best.rms)) return {};
        const R = s => { const c = 2 * s / (s * s + H * H); return Math.abs(c) < 1e-9 ? null : 1 / c; };
        const R4 = R(best.s);
        return { set: { R4: R4 == null ? 0 : Math.round(R4 * 100) / 100, back: Math.round((best.z - rx.surfaces[3].z) * 1000) / 1000 } };
      },
    },
  };
});
