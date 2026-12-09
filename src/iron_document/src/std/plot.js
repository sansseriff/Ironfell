// std:plot's kernel (plans/bitter-lesson/plan-1.md, BL-3): the plot's
// drawing, as code. The shell (plot.xml) owns the ports, the view and its
// pan and zoom, the frame, the axis titles and the animation. This draws the
// ticks and their labels, the grid, every series, the marks, the reference
// lines, the cursor and the legend, in plot-area px for the view it is given.
// It echoes that view, so the shell can move what it drew with the live view
// (a native transform) until the next answer.
//
// Values arrive in SI; `x_shown`/`y_shown` are the view's ends in the units
// the axes show, so ticks fall on round numbers of those units.
function run(i) {
  const W = Math.max(1, i.w), H = Math.max(1, i.h);
  const [x0, x1] = i.x, [y0, y1] = i.y;
  const [u0, u1] = i.x_shown, [v0, v1] = i.y_shown;
  const X = (x) => ((x - x0) / (x1 - x0 || 1)) * W;
  const Y = (y) => H - ((y - y0) / (y1 - y0 || 1)) * H;
  // Shown units to SI, and back (affine: a unit may have an offset).
  const fromX = (u) => x0 + ((u - u0) / (u1 - u0 || 1)) * (x1 - x0);
  const fromY = (v) => y0 + ((v - v0) / (v1 - v0 || 1)) * (y1 - y0);
  const shownY = (y) => v0 + ((y - y0) / (y1 - y0 || 1)) * (v1 - v0);
  const r1 = (n) => Math.round(n * 10) / 10;
  const ok = (n) => typeof n === 'number' && Number.isFinite(n);

  // Ticks: about one per 70 px across and 40 px up, on 1, 2 or 5 times a
  // power of ten. The grid runs a view's width past each side, so a pan
  // shows lines before the next answer; labels are the view's own.
  const axis = (lo, hi, count) => {
    const span = hi - lo;
    if (!(span > 0)) return { step: 1, all: [], shown: [] };
    const raw = span / count, mag = Math.pow(10, Math.floor(Math.log10(raw)));
    const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw * 0.999) ?? 10 * mag;
    const all = [];
    for (let k = Math.ceil((lo - span) / step); k * step <= hi + span + step * 1e-9; k++) all.push(k * step);
    const eps = step * 1e-9;
    return { step, all, shown: all.filter((t) => t >= lo - eps && t <= hi + eps) };
  };
  const label = (t, step) => {
    if (Math.abs(t) < step * 1e-9) return '0';
    if (Math.abs(t) >= 1e6 || Math.abs(t) < 1e-4) return t.toExponential(Math.max(0, Math.min(6, Math.round(-Math.log10(step / Math.abs(t)))))).replace(/\.?0+e/, 'e');
    const d = Math.max(0, Math.min(12, -Math.floor(Math.log10(step) + 1e-9)));
    return String(+t.toFixed(d));
  };
  const clamp = (n, a, b) => Math.max(a, Math.min(b, n));
  const tx = axis(u0, u1, clamp(Math.floor(W / 70), 2, 8));
  const ty = axis(v0, v1, clamp(Math.floor(H / 40), 2, 8));
  const xpx = (u) => r1(X(fromX(u))), ypx = (v) => r1(Y(fromY(v)));
  let grid = '';
  if (i.grid) {
    for (const u of tx.all) grid += `M ${xpx(u)} ${-H} L ${xpx(u)} ${2 * H} `;
    for (const v of ty.all) grid += `M ${-W} ${ypx(v)} L ${2 * W} ${ypx(v)} `;
  }
  const xTicks = tx.shown.map((u, k) => ({ key: `x${k}`, x: xpx(u), text: label(u, tx.step) }));
  const yTicks = ty.shown.map((v, k) => ({ key: `y${k}`, y: ypx(v), text: label(v, ty.step) }));
  const xMarks = xTicks.map((t) => `M ${t.x} ${H} L ${t.x} ${H + 4}`).join(' ');
  const yMarks = yTicks.map((t) => `M -4 ${t.y} L 0 ${t.y}`).join(' ');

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
  const base = r1(clamp(Y(0), 0, H));
  const xs = i.xs ?? [];
  const all = [{ ys: i.ys ?? [], style: i.style, color: i.color, label: '', tone: 0 }]
    .concat((i.series ?? []).map((s, k) => ({ ys: s.ys ?? [], style: typeof s.style === 'string' && s.style !== 'auto' ? s.style : i.style, color: s.color, label: s.label ?? '', tone: 1 + (k % 4) })));
  const dots = [];
  const paths = all.map((s, k) => {
    const n = Math.min(xs.length, s.ys.length);
    const pts = [];
    for (let j = 0; j < n; j++) pts.push(ok(xs[j]) && ok(s.ys[j]) ? [X(xs[j]), Y(s.ys[j])] : null);
    const kept = s.style === 'scatter' || s.style === 'bars' ? pts.filter(Boolean) : runs(pts).flatMap((r) => [...lttb(r, Math.max(3, Math.ceil(W * 2))), null]);
    for (const p of kept) if (p) dots.push(p);
    let d = '';
    if (s.style === 'scatter') d = kept.map((p) => ring(p[0], p[1], 3)).join('');
    else if (s.style === 'bars') {
      const bw = Math.max(1, (W / Math.max(1, n)) * 0.7);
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
      dash: s.style === 'dashed' ? '7 5' : '',
    };
  });
  // The first drawn on top, as before: more series under it.
  paths.push(paths.shift());

  const marks = (i.marks ?? []).filter((m) => ok(m.x) && ok(m.y)).map((m, k) => ({
    key: `m${k}`, x: r1(X(m.x)), y: r1(Y(m.y)), d: ring(0, 0, 5), label: m.label ?? '', color: hex(m.color),
  }));
  const lines = (i.lines ?? []).filter((l) => ok(l.at)).map((l, k) => {
    const v = l.axis === 'x', p = r1(v ? X(l.at) : Y(l.at));
    return {
      key: `l${k}`, d: v ? `M ${p} ${-H} L ${p} ${2 * H}` : `M ${-W} ${p} L ${2 * W} ${p}`, dash: l.style === 'solid' ? '' : '6 4',
      label: l.label ?? '', lx: v ? p + 4 : W - 124, ly: v ? 4 : p - 16, align: v ? 'left' : 'right',
    };
  });
  let cursor = { d: '', dot: '', text: '', tx: 0, ty: 0 };
  if (ok(i.cursor)) {
    const cx = r1(X(i.cursor));
    cursor.d = `M ${cx} ${-H} L ${cx} ${2 * H}`;
    if (ok(i.y_at)) {
      const cy = r1(Y(i.y_at)), shown = shownY(i.y_at);
      cursor = { ...cursor, dot: ring(cx, cy, 4), text: String(+shown.toPrecision(3)) + (i.y_unit ? ` ${i.y_unit}` : ''), tx: cx + 6, ty: cy - 20 };
    }
  }

  // The legend: series with a label, in the corner where it covers the
  // fewest points.
  const entries = paths.filter((p) => p.label);
  let legend = [];
  if (entries.length) {
    const bw = 30 + Math.max(...entries.map((e) => e.label.length)) * 6.2, bh = 8 + entries.length * 16;
    const corners = [[W - bw - 8, 8], [8, 8], [W - bw - 8, H - bh - 8], [8, H - bh - 8]];
    const covered = ([cx, cy]) => dots.filter(([px, py]) => px >= cx && px <= cx + bw && py >= cy && py <= cy + bh).length;
    const [lx, ly] = corners.reduce((best, c) => (covered(c) < covered(best) ? c : best));
    legend = entries.map((e, k) => ({ key: e.key, x: r1(lx), y: r1(ly + 4 + k * 16), w: r1(bw), text: e.label, tone: e.tone, color: e.color }));
  }

  // The heatmap's box (BL-3 follow-up 3): the shell draws its cells as a
  // raster, bound to the data directly; this places it, its bottom edge at y0.
  let heat = null;
  const hm = i.heat;
  if (hm && [hm.x0, hm.x1, hm.y0, hm.y1].every(ok)) {
    const [a, b] = [X(hm.x0), X(hm.x1)], [c, d] = [Y(hm.y0), Y(hm.y1)];
    heat = { x: r1(Math.min(a, b)), y: r1(Math.max(c, d)), w: r1(Math.abs(b - a)), h: r1(Math.abs(d - c)) };
  }

  return {
    data: {
      view: { x0: u0, x1: u1, y0: v0, y1: v1, w: W, h: H },
      grid, xTicks, yTicks, xMarks, yMarks, paths, marks, lines, cursor, legend, heat,
    },
  };
}
