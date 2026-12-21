// Paths and legend for the measured plot area. Echo the projected view so
// the shell can carry these paths through a pan while the next answer runs.
function run(i, ui) {
  if (!i.projection.x) return { data: {} };
  const { w: W, h: H } = i.projection;
  const space = plotSpace(i.projection, ui);
  const { textW, ok, xk, okX, okY, r1, clamp, view } = space;
  const X = (x) => space.X(x) * W;
  const Y = (y) => H - space.Y(y) * H;
  // What a person moved or restyled, by part key (the shell's `overrides`).
  const ov = i.overrides && typeof i.overrides === 'object' ? i.overrides : {};
  const num = (v, d) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
  // Series: points in px, thinned to the area's width (LTTB keeps a curve's
  // shape), drawn by style. Colour: a token by `tone`, or the series' own.
  const hex = (c) => {
    if (!Array.isArray(c) || c.length < 3 || !c.every(ok)) return '';
    const h = (n) => Math.round(clamp(n, 0, 1) * 255).toString(16).padStart(2, '0');
    return `#${h(c[0])}${h(c[1])}${h(c[2])}${h(c[3] ?? 1)}`;
  };
  const lttb = (pts, keep) => {
    if (pts.length <= keep || keep < 3) return pts;
    const out = [pts[0]], every = (pts.length - 2) / (keep - 2);
    let a = 0;
    for (let k = 0; k < keep - 2; k++) {
      const s = Math.floor((k + 1) * every) + 1, e = Math.min(Math.floor((k + 2) * every) + 1, pts.length);
      let ax = 0, ay = 0;
      for (let j = s; j < e; j++) { ax += pts[j][0]; ay += pts[j][1]; }
      ax /= Math.max(1, e - s); ay /= Math.max(1, e - s);
      const from = Math.floor(k * every) + 1, to = Math.floor((k + 1) * every) + 1;
      let best = from, area = -1;
      for (let j = from; j < to; j++) {
        const t = Math.abs((pts[a][0] - ax) * (pts[j][1] - pts[a][1]) - (pts[a][0] - pts[j][0]) * (ay - pts[a][1]));
        if (t > area) { area = t; best = j; }
      }
      out.push(pts[best]);
      a = best;
    }
    out.push(pts[pts.length - 1]);
    return out;
  };
  const ring = (x, y, r) => `M ${r1(x - r)} ${r1(y)} A ${r} ${r} 0 1 0 ${r1(x + r)} ${r1(y)} A ${r} ${r} 0 1 0 ${r1(x - r)} ${r1(y)} Z `;
  const runs = (pts) => {
    // Unbroken runs: a gap (a NaN) starts a new one.
    const out = [[]];
    for (const p of pts) if (p) out[out.length - 1].push(p); else if (out[out.length - 1].length) out.push([]);
    return out.filter((r) => r.length);
  };
  const polyline = (run) => run.map((p, k) => `${k ? 'L' : 'M'} ${r1(p[0])} ${r1(p[1])}`).join(' ');
  const smooth = (run) => {
    if (run.length < 3) return polyline(run);
    let d = `M ${r1(run[0][0])} ${r1(run[0][1])}`;
    for (let k = 0; k < run.length - 1; k++) {
      const p0 = run[Math.max(0, k - 1)], p1 = run[k], p2 = run[k + 1], p3 = run[Math.min(run.length - 1, k + 2)];
      const c1 = [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6], c2 = [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
      d += ` C ${r1(c1[0])} ${r1(c1[1])} ${r1(c2[0])} ${r1(c2[1])} ${r1(p2[0])} ${r1(p2[1])}`;
    }
    return d;
  };
  const base = r1(clamp(okY(0) ? Y(0) : H, 0, H));
  const xs = i.xs ?? [];
  const all = [{ ys: i.ys ?? [], style: i.style, color: i.color, label: '', tone: 0 }]
    .concat((i.series ?? []).map((s, k) => ({ ys: s.ys ?? [], style: typeof s.style === 'string' && s.style !== 'auto' ? s.style : i.style, color: s.color, label: s.label ?? '', tone: 1 + (k % 4) })));
  const dots = [];
  const paths = all.map((s, k) => {
    const n = Math.min(xs.length, s.ys.length);
    const pts = [];
    for (let j = 0; j < n; j++) pts.push(okX(xs[j]) && okY(s.ys[j]) ? [X(xs[j]), Y(s.ys[j])] : null);
    const kept = s.style === 'scatter' || s.style === 'bars' ? pts.filter(Boolean) : runs(pts).flatMap((r) => [...lttb(r, Math.max(3, Math.ceil(W * 2))), null]);
    for (const p of kept) if (p) dots.push(p);
    let d = '';
    if (s.style === 'scatter') d = kept.map((p) => ring(p[0], p[1], 3)).join('');
    else if (s.style === 'bars') {
      const bw = Math.max(1, (xk === 'category' ? Math.abs(X(1) - X(0)) : W / Math.max(1, n)) * 0.7);
      d = kept.map((p) => {
        // At least 1 px tall, standing on the baseline.
        const tip = r1(Math.abs(p[1] - base) < 1 ? base + (p[1] < base ? -1 : 1) : p[1]), [a, b] = [r1(p[0] - bw / 2), r1(p[0] + bw / 2)];
        return `M ${a} ${base} L ${b} ${base} L ${b} ${tip} L ${a} ${tip} Z`;
      }).join(' ');
    } else {
      const parts = runs(kept);
      d = parts.map(s.style === 'smooth' ? smooth : polyline).join(' ');
      if (s.style === 'area') d = parts.map((r) => `${polyline(r)} L ${r1(r[r.length - 1][0])} ${base} L ${r1(r[0][0])} ${base} Z`).join(' ');
      if (s.style === 'line+markers') d += ' ' + parts.flat().map((p) => ring(p[0], p[1], 3)).join('');
    }
    const color = hex(s.color);
    return {
      key: `s${k}`, d, tone: color ? -1 : s.tone, color, label: s.label,
      stroke: s.style !== 'scatter' && s.style !== 'bars', fill: s.style === 'scatter' || s.style === 'bars' ? 1 : s.style === 'area' ? 0.18 : 0,
      dash: s.style === 'dashed' ? '7 5' : '', width: num(ov[`s${k}`]?.width, 2),
    };
  });
  // The first drawn on top, as before: more series under it.
  paths.push(paths.shift());

  // The legend: series with a label, in the corner where it covers the
  // fewest points.
  const entries = paths.filter((p) => p.label);
  let legend = [];
  if (entries.length) {
    const bw = r1(30 + Math.max(...entries.map((e) => textW(e.label, 11)))), bh = 8 + entries.length * 16;
    const corners = [[W - bw - 8, 8], [8, 8], [W - bw - 8, H - bh - 8], [8, H - bh - 8]];
    const covered = ([cx, cy]) => dots.filter(([px, py]) => px >= cx && px <= cx + bw && py >= cy && py <= cy + bh).length;
    // Where a person put it, else the emptiest corner.
    const auto = corners.reduce((best, c) => (covered(c) < covered(best) ? c : best));
    const lx = num(ov.legend?.x, auto[0]), ly = num(ov.legend?.y, auto[1]);
    const drag = { input: 'overrides', key: 'legend', fx: 'x', fy: 'y', vx: lx, vy: ly, minx: 0, maxx: Math.max(0, W - bw), miny: 0, maxy: Math.max(0, H - bh) };
    legend = entries.map((e, k) => ({ key: e.key, x: r1(lx), y: r1(ly + 4 + k * 16), w: r1(bw), text: e.label, tone: e.tone, color: e.color, drag }));
  }

  return { data: { view: view(W, H), paths, legend,
    markDrag: { input: 'overrides', fx: 'dx', fy: 'dy' } } };
}
