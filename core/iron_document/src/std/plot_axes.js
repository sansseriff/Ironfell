// Measure tick labels and publish only the resulting geometry to series.
function run(i, ui) {
  const space = plotSpace(i, ui);
  const { textW, ok, xk, yk, Tx, Ty, Pxi, Pyi, okX, okY, r1, clamp, view } = space;
  const boxW = Math.max(1, i.w), boxH = Math.max(1, i.h);
  const snap4 = (n) => Math.ceil(n / 4) * 4;
  const mt = i.has_title ? 30 : 14;
  const mb = i.x_title ? 40 : 26;
  const yTitleW = i.y_title ? 20 : 6;
  const H = Math.max(1, boxH - mt - mb);
  let W = Math.max(1, boxW - (yTitleW + 32) - 16);
  const [x0, x1] = i.x, [y0, y1] = i.y;
  const [u0, u1] = i.x_shown, [v0, v1] = i.y_shown;
  const [t0, t1] = i.x_view, [s0, s1] = i.y_view;
  const X = (x) => space.X(x) * W;
  const Y = (y) => H - space.Y(y) * H;
  // SI to the units the axes show, and back (affine: a unit may have an offset).
  const fromX = (u) => x0 + ((u - u0) / (u1 - u0 || 1)) * (x1 - x0);
  const fromY = (v) => y0 + ((v - v0) / (v1 - v0 || 1)) * (y1 - y0);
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

  const lines = (i.lines ?? []).filter((l) => (l.axis === 'x' ? okX : okY)(l.at)).map((l, k) => {
    const v = l.axis === 'x', p = r1(v ? X(l.at) : Y(l.at));
    return {
      key: `l${k}`, d: v ? `M ${p} ${-H} L ${p} ${2 * H}` : `M ${-W} ${p} L ${2 * W} ${p}`, dash: l.style === 'solid' ? '' : '6 4',
      label: l.label ?? '', lx: v ? p + 4 : W - 124, ly: v ? 4 : p - 16, align: v ? 'left' : 'right',
    };
  });
  const projection = { x: i.x, y: i.y, x_view: i.x_view, y_view: i.y_view,
    x_plain: i.x_plain, y_plain: i.y_plain, x_scale: xk, y_scale: yk, w: W, h: H };
  return { data: { projection, view: view(W, H), ml, mt, aw: W, ah: H, yw, xw,
    grid, xTicks, yTicks, xMarks, yMarks, lines } };
}
