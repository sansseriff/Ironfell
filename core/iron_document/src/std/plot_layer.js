// Shared kernel for Recharts-style open plot children (BL-21):
// std:plot_line, std:plot_area, std:plot_grid, std:plot_axis, std:plot_legend.
// Reads only the selected samples and compact scale projection and
// draws into the plot area's exact pixel box (w × h) supplied by the layers slot.
function draw(i, ui) {
  const f = i.frame && typeof i.frame === 'object' ? i.frame : {};
  const W = Math.max(1, Number(i.w) || 1), H = Math.max(1, Number(i.h) || 1);
  const ok = (v) => typeof v === 'number' && Number.isFinite(v);
  const rd = (v) => Math.round(v * 100) / 100;
  const xk = f.x_scale ?? 'linear', yk = f.y_scale ?? 'linear';
  const Tx = xk === 'log' ? (m) => (m > 0 ? Math.log10(m) : NaN) : xk === 'symlog' ? (m) => Math.sign(m) * Math.log10(1 + Math.abs(m)) : (m) => m;
  const Ty = yk === 'log' ? (m) => (m > 0 ? Math.log10(m) : NaN) : yk === 'symlog' ? (m) => Math.sign(m) * Math.log10(1 + Math.abs(m)) : (m) => m;
  const vx0 = ok(f.vx0) ? f.vx0 : 0, vx1 = ok(f.vx1) && f.vx1 !== vx0 ? f.vx1 : vx0 + 1;
  const vy0 = ok(f.vy0) ? f.vy0 : 0, vy1 = ok(f.vy1) && f.vy1 !== vy0 ? f.vy1 : vy0 + 1;
  const px = (x) => ((Tx(x) - vx0) / (vx1 - vx0)) * W;
  const py = (y) => H - ((Ty(y) - vy0) / (vy1 - vy0)) * H;
  const samples = (value) => Array.isArray(value) ? value : [];
  const xs = samples(i.xs);

  if (i.kind === 'line') {
    const ys = samples(i.ys);
    const n = Math.min(xs.length, ys.length);
    const segs = [];
    let cur = [];
    for (let k = 0; k < n; k++) {
      const x = px(xs[k]), y = py(ys[k]);
      if (ok(x) && ok(y)) cur.push([x, y]);
      else if (cur.length) { segs.push(cur); cur = []; }
    }
    if (cur.length) segs.push(cur);
    const d = segs.map((pts) => {
      if (pts.length === 1) return `M ${rd(pts[0][0])} ${rd(pts[0][1])} l 0.01 0`;
      if (!i.smooth || pts.length < 3) return pts.map((p, k) => `${k ? 'L' : 'M'} ${rd(p[0])} ${rd(p[1])}`).join(' ');
      let s = `M ${rd(pts[0][0])} ${rd(pts[0][1])}`;
      for (let k = 0; k + 1 < pts.length; k++) {
        const p0 = pts[Math.max(0, k - 1)], p1 = pts[k], p2 = pts[k + 1], p3 = pts[Math.min(pts.length - 1, k + 2)];
        s += ` C ${rd(p1[0] + (p2[0] - p0[0]) / 6)} ${rd(p1[1] + (p2[1] - p0[1]) / 6)} ${rd(p2[0] - (p3[0] - p1[0]) / 6)} ${rd(p2[1] - (p3[1] - p1[1]) / 6)} ${rd(p2[0])} ${rd(p2[1])}`;
      }
      return s;
    }).join(' ');
    return { d };
  }

  if (i.kind === 'area') {
    const hi = samples(i.high), lo = i.low ? samples(i.low) : null;
    const n = Math.min(xs.length, hi.length, lo ? lo.length : Infinity);
    const segs = [];
    let cur = [];
    for (let k = 0; k < n; k++) {
      const x = px(xs[k]), y1 = py(hi[k]), y0 = lo ? py(lo[k]) : py(0);
      if (ok(x) && ok(y1) && ok(y0)) cur.push([x, y0, y1]);
      else if (cur.length) { segs.push(cur); cur = []; }
    }
    if (cur.length) segs.push(cur);
    const d = segs.filter((s) => s.length >= 2).map((s) => {
      const top = s.map((p, k) => `${k ? 'L' : 'M'} ${rd(p[0])} ${rd(p[2])}`).join(' ');
      const bot = [...s].reverse().map((p) => `L ${rd(p[0])} ${rd(p[1])}`).join(' ');
      return `${top} ${bot} Z`;
    }).join(' ');
    return { d };
  }

  if (i.kind === 'grid') {
    const ticks = (a, b, span, k) => {
      const lo = Math.min(a, b), hi = Math.max(a, b);
      if (k === 'log') {
        const out = [];
        for (let e = Math.ceil(lo); e <= Math.floor(hi); e++) out.push(e);
        return out;
      }
      const raw = (hi - lo) / Math.max(3, Math.floor(span / 80));
      const p10 = Math.pow(10, Math.floor(Math.log10(Math.abs(raw) || 1)));
      const step = ([1, 2, 2.5, 5, 10].find((m) => m * p10 >= raw) ?? 10) * p10;
      const out = [];
      for (let v = Math.ceil(lo / step) * step; v <= hi + step * 1e-6; v += step) out.push(v);
      return out;
    };
    const parts = [];
    if (i.vertical !== false) for (const t of ticks(vx0, vx1, W, xk)) parts.push(`M ${rd(((t - vx0) / (vx1 - vx0)) * W)} 0 L ${rd(((t - vx0) / (vx1 - vx0)) * W)} ${rd(H)}`);
    if (i.horizontal !== false) for (const t of ticks(vy0, vy1, H, yk)) parts.push(`M 0 ${rd(H - ((t - vy0) / (vy1 - vy0)) * H)} L ${rd(W)} ${rd(H - ((t - vy0) / (vy1 - vy0)) * H)}`);
    return { d: parts.join(' ') };
  }

  if (i.kind === 'axis') {
    const at = Number(i.at);
    if (!ok(at)) return { d: '', text: '', lx: 0, ly: 0, align: 'left' };
    if (i.axis === 'x') {
      const x = px(at);
      if (!ok(x) || x < -2 || x > W + 2) return { d: '', text: '', lx: 0, ly: 0, align: 'left' };
      const right = x > W * 0.7;
      return { d: `M ${rd(x)} 0 L ${rd(x)} ${rd(H)}`, text: String(i.label ?? ''), lx: rd(right ? x - 124 : x + 4), ly: 6, align: right ? 'right' : 'left' };
    }
    const y = py(at);
    if (!ok(y) || y < -2 || y > H + 2) return { d: '', text: '', lx: 0, ly: 0, align: 'left' };
    return { d: `M 0 ${rd(y)} L ${rd(W)} ${rd(y)}`, text: String(i.label ?? ''), lx: rd(W - 124), ly: rd(y < 18 ? y + 4 : y - 14), align: 'right' };
  }

  if (i.kind === 'legend') {
    const entries = Array.isArray(i.entries) ? i.entries : [];
    const tw = (s) => (ui?.measure ? ui.measure(String(s), { fontSize: 11 }).width : String(s).length * 6.5);
    const mw = entries.reduce((m, e) => Math.max(m, tw(e.label ?? '')), 0);
    const bw = Math.round(mw + 34), bh = entries.length ? entries.length * 18 + 10 : 0;
    const pos = String(i.position ?? 'top-right');
    const bx = pos.includes('left') ? 8 : Math.max(8, W - bw - 8);
    const by = pos.includes('bottom') ? Math.max(8, H - bh - 8) : 8;
    const hex = (c) => (Array.isArray(c) ? '#' + c.slice(0, 3).map((v) => Math.round(Math.max(0, Math.min(1, v)) * 255).toString(16).padStart(2, '0')).join('') : String(c || '#1c7ed6'));
    const items = entries.map((e, k) => ({
      key: `l${k}`, x: bx + 8, y: by + 8 + k * 18, text: String(e.label ?? ''), color: hex(e.color),
      dash: e.style === 'dashed' ? '4 2' : '', isArea: e.style === 'area', isDot: e.style === 'dot',
    }));
    return { bx, by, bw, bh, items };
  }
  return {};
}
// One picture, worked out again when anything it reads changes.
defineModel((inputs, ui) => {
  const drawn = ui.derived(() => draw(Object.fromEntries(Object.keys(inputs).map((k) => [k, inputs[k]()])), ui));
  return { outputs: Object.fromEntries(['d', 'text', 'lx', 'ly', 'align', 'bx', 'by', 'bw', 'bh', 'items'].map((k) => [k, () => drawn()[k]])) };
});
