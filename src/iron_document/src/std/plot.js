// std:plot's kernel (plans/bitter-lesson/plan-1.md, BL-3): the plot's
// drawing, as code. The shell (plot.xml) owns the ports, the view and its
// pan and zoom, the frame, the axis titles and the animation. This draws the
// ticks and their labels, the grid, every series, the marks, the reference
// lines, the cursor and the legend, in plot-area px for the view it is given.
// It echoes that view, so the shell can move what it drew with the live view
// (a native transform) until the next answer.
//
// Values arrive in SI; `x_shown`/`y_shown` are the view's ends in the units
// the axes show, so ticks fall on round numbers of those units. Each axis has
// a scale (linear, log, symlog, time, category; BL-3 follow-up 2), and the
// view's ends in its space (`x_view`/`y_view`), which it echoes.
function run(i, ui) {
  const boxW = Math.max(1, i.w), boxH = Math.max(1, i.h);
  const textW = (t, fontSize) => (ui?.measure ? ui.measure(String(t), { fontSize }).width : String(t).length * fontSize * 0.58);
  const snap4 = (n) => Math.ceil(n / 4) * 4;
  const mt = i.has_title ? 30 : 14;
  const mb = i.x_title ? 40 : 26;
  const yTitleW = i.y_title ? 20 : 6;
  const H = Math.max(1, boxH - mt - mb);
  let W = Math.max(1, boxW - (yTitleW + 32) - 16);
  const [x0, x1] = i.x, [y0, y1] = i.y;
  const [u0, u1] = i.x_shown, [v0, v1] = i.y_shown;
  const ok = (n) => typeof n === 'number' && Number.isFinite(n);
  const xk = i.x_scale ?? 'linear', yk = i.y_scale ?? 'linear';
  // A scale: a value's place along its axis, from its magnitude in the
  // axis's unit (`x_plain`: the view's ends in it), and back. The shell's
  // own formulas, `$xT`/`$xTi`, must agree; the view's ends come in it.
  const scale = (k) => k === 'log' ? [Math.log10, (t) => Math.pow(10, t)]
    : k === 'symlog' ? [(m) => Math.sign(m) * Math.log10(1 + Math.abs(m)), (t) => Math.sign(t) * (Math.pow(10, Math.abs(t)) - 1)]
    : [(m) => m, (t) => t];
  const [Tx] = scale(xk), [Ty] = scale(yk);
  const [p0, p1] = i.x_plain ?? [x0, x1], [q0, q1] = i.y_plain ?? [y0, y1];
  const Px = (x) => p0 + ((x - x0) / (x1 - x0 || 1)) * (p1 - p0), Pxi = (p) => x0 + ((p - p0) / (p1 - p0 || 1)) * (x1 - x0);
  const Py = (y) => q0 + ((y - y0) / (y1 - y0 || 1)) * (q1 - q0), Pyi = (q) => y0 + ((q - q0) / (q1 - q0 || 1)) * (y1 - y0);
  const [t0, t1] = i.x_view ?? [Tx(p0), Tx(p1)], [s0, s1] = i.y_view ?? [Ty(q0), Ty(q1)];
  const X = (x) => ((Tx(Px(x)) - t0) / (t1 - t0 || 1)) * W;
  const Y = (y) => H - ((Ty(Py(y)) - s0) / (s1 - s0 || 1)) * H;
  // A value the axis can place (a log axis cannot place zero).
  const okX = (x) => ok(x) && ok(X(x)), okY = (y) => ok(y) && ok(Y(y));
  // SI to the units the axes show, and back (affine: a unit may have an offset).
  const fromX = (u) => x0 + ((u - u0) / (u1 - u0 || 1)) * (x1 - x0);
  const fromY = (v) => y0 + ((v - v0) / (v1 - v0 || 1)) * (y1 - y0);
  const shownY = (y) => v0 + ((y - y0) / (y1 - y0 || 1)) * (v1 - v0);
  const r1 = (n) => Math.round(n * 10) / 10;
  // What a person moved or restyled, by part key (the shell's `overrides`).
  const ov = i.overrides && typeof i.overrides === 'object' ? i.overrides : {};
  const num = (v, d) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
  const clamp = (n, a, b) => Math.max(a, Math.min(b, n));

  // Ticks: about one per 70 px across and 40 px up, at least three per axis,
  // with SI-formatted labels (1k, 10k, 1M) instead of raw `1e+6` (`BL-18`).
  const SI = [[1e12, 'T'], [1e9, 'G'], [1e6, 'M'], [1e3, 'k'], [1, ''], [1e-3, 'm'], [1e-6, 'µ'], [1e-9, 'n'], [1e-12, 'p']];
  const fmtSI = (v, step) => {
    const av = Math.abs(v);
    for (const [k, s] of SI) {
      if (av >= k * 0.999999) {
        const scaled = v / k;
        const d = step ? Math.max(0, Math.min(6, -Math.floor(Math.log10(step / k) + 1e-9))) : 6;
        return `${+scaled.toFixed(d)}${s}`;
      }
    }
    const e = Math.floor(Math.log10(av)), m = v / Math.pow(10, e);
    return Math.abs(Math.abs(m) - 1) < 1e-6 ? `${v < 0 ? '-' : ''}10^${e}` : `${+m.toPrecision(3)}×10^${e}`;
  };
  const label = (t, step) => {
    if (Math.abs(t) < step * 1e-9) return '0';
    const av = Math.abs(t);
    if (av >= 1e4 || (av >= 1e3 && step >= 100) || av < 1e-3) return fmtSI(t, step);
    const d = Math.max(0, Math.min(12, -Math.floor(Math.log10(step) + 1e-9)));
    return String(+t.toFixed(d));
  };
  const plain = (v) => {
    if (v === 0) return '0';
    const av = Math.abs(v);
    if (av >= 1e3 || av < 1e-3) return fmtSI(v, 0);
    return String(+v.toPrecision(6));
  };
  // Linear: 1, 2, 2.5 or 5 times a power of ten, stepping down if fewer than
  // three ticks land inside the visible range (`BL-18`).
  const linear = (lo, hi, count, from) => {
    const span = hi - lo;
    if (!(span > 0)) return [];
    const raw = span / Math.max(3, count), mag = Math.pow(10, Math.floor(Math.log10(raw)));
    const steps = [0.2, 0.25, 0.5, 1, 2, 2.5, 5, 10].map((m) => m * mag);
    let idx = steps.findIndex((s) => s >= raw * 0.999);
    if (idx < 0) idx = steps.length - 1;
    let step = steps[idx];
    while (idx > 0) {
      const nVis = Math.floor(hi / step + 1e-9) - Math.ceil(lo / step - 1e-9) + 1;
      if (nVis >= 3) break;
      step = steps[--idx];
    }
    const out = [];
    for (let k = Math.ceil((lo - span) / step); k * step <= hi + span + step * 1e-9 && out.length < 400; k++) out.push([from(k * step), label(k * step, step)]);
    return out;
  };
  // Log: whole decades (every few when there are many), with 2 and 5 when
  // there are few (or fewer than 3 decades visible). Symlog: zero and ± decades.
  const decades = (lo, hi, count, Pi) => {
    const span = hi - lo, a = Math.floor(lo - span), b = Math.ceil(hi + span), every = Math.max(1, Math.ceil(span / Math.max(3, count)));
    const visDecades = Math.floor(hi + 1e-9) - Math.ceil(lo - 1e-9) + 1;
    const sub = span * 2 <= count || visDecades < 3;
    const out = [];
    for (let e = Math.floor(a / every) * every; e <= b && out.length < 400; e += every) {
      const v = Math.pow(10, e);
      out.push([Pi(v), plain(v)]);
      if (sub) for (const m of [2, 5]) out.push([Pi(m * v), plain(m * v)]);
    }
    return out;
  };
  const symlog = (lo, hi, count, Pi, T) => {
    // Zero, then ± every few decades, as far out as a view past each side;
    // a decade too close to zero to label is left out.
    const span = hi - lo, every = Math.max(1, Math.ceil(span / count)), gap = span / count;
    const reach = Math.max(Math.abs(lo), Math.abs(hi)) + span;
    const out = [];
    if (lo - span <= 0 && hi + span >= 0) out.push([Pi(0), '0']);
    for (let e = 0; T(Math.pow(10, e)) <= reach && e < 300; e += every) {
      const v = Math.pow(10, e);
      if (T(v) < gap * 0.6) continue;
      for (const s of [-v, v]) if (T(s) >= lo - span && T(s) <= hi + span) out.push([Pi(s), plain(s)]);
    }
    return out;
  };
  // Time: seconds since 1970 (UTC), on round seconds, minutes, hours, days,
  // months or years, labelled at the step's grain.
  const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  const time = (lo, hi, count) => {
    const span = hi - lo;
    if (!(span > 0)) return [];
    const raw = span / count;
    const pad = (n) => String(n).padStart(2, '0');
    const fmt = (s, grain) => {
      const d = new Date(s * 1000);
      if (grain === 'year') return String(d.getUTCFullYear());
      if (grain === 'month') return `${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
      if (grain === 'day') return `${MONTHS[d.getUTCMonth()]} ${d.getUTCDate()}`;
      const hm = `${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
      if (grain === 'minute') return d.getUTCHours() === 0 && d.getUTCMinutes() === 0 ? `${MONTHS[d.getUTCMonth()]} ${d.getUTCDate()}` : hm;
      return `${hm}:${pad(d.getUTCSeconds())}`;
    };
    const fixed = [[1, 'second'], [2, 'second'], [5, 'second'], [10, 'second'], [15, 'second'], [30, 'second'], [60, 'minute'], [120, 'minute'], [300, 'minute'], [600, 'minute'], [900, 'minute'], [1800, 'minute'], [3600, 'minute'], [10800, 'minute'], [21600, 'minute'], [43200, 'minute'], [86400, 'day'], [172800, 'day'], [604800, 'day'], [1209600, 'day']];
    const pick = fixed.find(([s]) => s >= raw * 0.999);
    const out = [];
    if (pick) {
      const [step, grain] = pick;
      for (let k = Math.ceil((lo - span) / step); k * step <= hi + span && out.length < 400; k++) out.push([k * step, fmt(k * step, grain)]);
      return out;
    }
    // Months and years step on the calendar.
    const months = [1, 3, 6, 12, 24, 60, 120, 240, 600, 1200].find((m) => m * 2629746 >= raw * 0.999) ?? 1200;
    const first = new Date((lo - span) * 1000);
    let m = first.getUTCFullYear() * 12 + first.getUTCMonth();
    m = Math.ceil(m / months) * months;
    for (; out.length < 400; m += months) {
      const s = Date.UTC(Math.floor(m / 12), m % 12, 1) / 1000;
      if (s > hi + span) break;
      out.push([s, fmt(s, months >= 12 ? 'year' : 'month')]);
    }
    return out;
  };
  // Category: one per whole number, labelled from the list, every few when
  // they crowd.
  const category = (lo, hi, count) => {
    const span = hi - lo, every = Math.max(1, Math.ceil(span / Math.max(1, count * 1.5)));
    const out = [];
    for (let k = Math.ceil((lo - span) / every) * every; k <= hi + span && out.length < 400; k += every) {
      const name = (i.categories ?? [])[k];
      if (k >= 0 && typeof name === 'string') out.push([k, name]);
    }
    return out;
  };
  // Ticks as SI values and their labels; null for linear's. Log and symlog
  // tick the plain values (`[a, b]` is the view in the scale's space).
  const ticksFor = (k, [a, b], [lo, hi], count, Pi, T) => {
    // Under a decade, round numbers read better than 2 and 5.
    if (k === 'log') return b - a < 1 ? null : decades(a, b, count, Pi);
    if (k === 'symlog') return symlog(a, b, count, Pi, T);
    if (k === 'time') return time(lo, hi, count);
    if (k === 'category') return category(lo, hi, count);
    return null;
  };
  // Ticks and dynamic gutters (`BL-17`): measure the widest y-tick label to
  // size the left gutter, then pass 2 once if the right x-tick overhang moves
  // the right margin by more than 2 px.
  const yCount = clamp(Math.floor(H / 40), 3, 8);
  const yAll = ticksFor(yk, [s0, s1], [y0, y1], yCount, Pyi, Ty) ?? linear(v0, v1, yCount, fromY);
  const ypx = (y) => r1(Y(y));
  const inY = (y) => { const p = Y(y); return ok(p) && p >= -0.01 && p <= H + 0.01; };
  const tickKey = (axis, v) => `${axis}${String(+v.toPrecision(12)).replace('.', 'p').replace('-', 'n').replace('+', '')}`;
  const yTicks = yAll.filter(([y]) => inY(y)).map(([y, text]) => ({ key: tickKey('y', y), y: ypx(y), text }));
  const maxYW = Math.max(16, ...yTicks.map((t) => textW(t.text, 10)));
  const yw = Math.ceil(maxYW + 4);
  const ml = clamp(snap4(yTitleW + yw + 10), yTitleW + 20, Math.max(yTitleW + 20, boxW * 0.45));
  let mr = 16;
  let xAll = [], xTicks = [];
  const xpx = (x) => r1(X(x));
  const inX = (x) => { const p = X(x); return ok(p) && p >= -0.01 && p <= W + 0.01; };
  for (let pass = 0; pass < 2; pass++) {
    W = Math.max(1, boxW - ml - mr);
    const xCount = clamp(Math.floor(W / 70), 3, 8);
    xAll = ticksFor(xk, [t0, t1], [x0, x1], xCount, Pxi, Tx) ?? linear(u0, u1, xCount, fromX);
    xTicks = xAll.filter(([x]) => inX(x)).map(([x, text]) => ({ key: tickKey('x', x), x: xpx(x), text }));
    const overR = xTicks.reduce((m, t) => Math.max(m, t.x + textW(t.text, 10) / 2 - W), 0);
    const nextMr = clamp(snap4(Math.max(14, overR + 6)), 14, Math.max(14, boxW * 0.25));
    if (Math.abs(nextMr - mr) <= 2) break;
    mr = nextMr;
  }
  const xw = Math.max(40, Math.ceil(Math.max(0, ...xTicks.map((t) => textW(t.text, 10))) + 8));
  let grid = '';
  if (i.grid) {
    for (const [x] of xAll) if (okX(x)) grid += `M ${xpx(x)} ${-H} L ${xpx(x)} ${2 * H} `;
    for (const [y] of yAll) if (okY(y)) grid += `M ${-W} ${ypx(y)} L ${2 * W} ${ypx(y)} `;
  }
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

  // A mark's label stands up and right of it, or where a person dragged it
  // (its offset in the overrides, under the mark's key).
  const placed = () => (i.marks ?? []).map((x, k) => [x, k]).filter(([x]) => okX(x.x) && okY(x.y));
  const marks = placed().map(([m, k]) => ({ key: `m${k}`, x: r1(X(m.x)), y: r1(Y(m.y)), d: ring(0, 0, 5), color: hex(m.color) }));
  const markLabels = placed().filter(([m]) => m.label).map(([m, k]) => {
    const o = ov[`m${k}`] ?? {}, dx = num(o.dx, 8), dy = num(o.dy, -19);
    return {
      key: `m${k}`, x: r1(X(m.x) + dx), y: r1(Y(m.y) + dy), text: m.label, color: hex(m.color),
      drag: { input: 'overrides', key: `m${k}`, fx: 'dx', fy: 'dy', vx: dx, vy: dy },
    };
  });
  const lines = (i.lines ?? []).filter((l) => (l.axis === 'x' ? okX : okY)(l.at)).map((l, k) => {
    const v = l.axis === 'x', p = r1(v ? X(l.at) : Y(l.at));
    return {
      key: `l${k}`, d: v ? `M ${p} ${-H} L ${p} ${2 * H}` : `M ${-W} ${p} L ${2 * W} ${p}`, dash: l.style === 'solid' ? '' : '6 4',
      label: l.label ?? '', lx: v ? p + 4 : W - 124, ly: v ? 4 : p - 16, align: v ? 'left' : 'right',
    };
  });
  let cursor = { d: '', dot: '', text: '', tx: 0, ty: 0 };
  if (okX(i.cursor)) {
    const cx = r1(X(i.cursor));
    cursor.d = `M ${cx} ${-H} L ${cx} ${2 * H}`;
    if (okY(i.y_at)) {
      const cy = r1(Y(i.y_at)), shown = shownY(i.y_at);
      cursor = { ...cursor, dot: ring(cx, cy, 4), text: String(+shown.toPrecision(3)) + (i.y_unit ? ` ${i.y_unit}` : ''), tx: cx + 6, ty: cy - 20 };
    }
  }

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

  // The heatmap's box (BL-3 follow-up 3): the shell draws its cells as a
  // raster, bound to the data directly; this places it, its bottom edge at y0.
  let heat = null;
  const hm = i.heat;
  if (hm && okX(hm.x0) && okX(hm.x1) && okY(hm.y0) && okY(hm.y1)) {
    const [a, b] = [X(hm.x0), X(hm.x1)], [c, d] = [Y(hm.y0), Y(hm.y1)];
    heat = { x: r1(Math.min(a, b)), y: r1(Math.max(c, d)), w: r1(Math.abs(b - a)), h: r1(Math.abs(d - c)) };
  }

  return {
    data: {
      view: { x0: t0, x1: t1, y0: s0, y1: s1, w: W, h: H },
      ml, mt, aw: W, ah: H, yw, xw,
      grid, xTicks, yTicks, xMarks, yMarks, paths, marks, markLabels, lines, cursor, legend, heat,
    },
  };
}
