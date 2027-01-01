// stage: what a picture of this lesson is drawn with. Lengths are in units, 8 from the top of the screen to its bottom, (0, 0) in its middle and y upwards;
// line widths are in pixels of a screen 1080 high. Everything given may be a function (a signal), and is then followed.
import { glyphs, roman, settings } from 'computer modern';

export const WHITE = '#ffffff', GREY = '#bbbbbb', YELLOW = '#ffff00', PINK = '#d147bd', GREEN = '#83c167', RED = '#fc6255', BLUE = '#58c4dd', BLUE_D = '#29abca', BLUE_E = '#1c758a', TEAL = '#5cd0b3', BROWN = '#736357';
export const SCREEN = [1600, 900], UNIT = 112.5;
export const val = (p) => typeof p === 'function' ? p() : p;
export const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
export const mix = (a, b, t) => Array.isArray(a) ? a.map((v, i) => mix(v, b[i], t)) : a + (b - a) * t;
export const ease = (t) => { const u = clamp(t); return u * u * (3 - 2 * u); };
/** Of a move from 0 to 1, the part from a to b, as its own move. */
export const part = (t, a, b) => clamp((t - a) / (b - a));
/** There and back again. */
export const pulse = (t) => ease(1 - Math.abs(2 * clamp(t) - 1));
export const T = (s) => s.raw[0];
const r = (v) => Math.round(v * 100) / 100;

// Letters. An outline is a list of [letter, numbers], and as lines with how long they are for writing it.
const parsed = [], flat = [];
const outline = (n) => parsed[n] ??= [...glyphs[n].matchAll(/([MLQCZ])([^MLQCZ]*)/g)].map((m) => [m[1], (m[2].match(/-?[\d.]+/g) ?? []).map(Number)]);
const lines = (n) => flat[n] ??= (() => {
  const all = []; let line, p;
  for (const [c, v] of outline(n)) {
    if (c === 'M') { line = [v]; all.push(line); } else if (c === 'L') line.push(v); else if (c === 'Z') line.push(line[0]);
    else for (let i = 1; i <= 6; i++) { const t = i / 6, u = 1 - t; line.push(c === 'Q' ? [0, 1].map((k) => u * u * p[k] + 2 * u * t * v[k] + t * t * v[2 + k]) : [0, 1].map((k) => u ** 3 * p[k] + 3 * u * u * t * v[k] + 3 * u * t * t * v[2 + k] + t ** 3 * v[4 + k])); }
    p = line[line.length - 1];
  }
  return all.map((l) => { const far = [0]; for (let i = 1; i < l.length; i++) far.push(far[i - 1] + Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1])); return { l, far }; });
})();
/** Where the letters of some words or a formula stand, 1000 to an em. */
export const setting = (content) => {
  const s = settings[content]; if (s) return s;
  let w = 0; const put = [];
  for (const c of String(content)) { const [n, wide] = roman[c] ?? (() => { throw new Error(`No letter ${c} in Computer Modern here. Write a formula as T\`…\``); })(); if (n >= 0) put.push([n, w, 0, 1, '']); if (c === '…') { put.push([n, w + 445, 0, 1, ''], [n, w + 890, 0, 1, '']); w += 890; } w += wide; }
  return { w, up: 750, down: 250, put };
};
export const width = (content, size = 0.5) => setting(content).w / 1000 * size;
const letters = (put, k) => put.map(([n, x, y, s]) => outline(n).map(([c, v]) => c + v.map((q, i) => r(k * (i % 2 ? -(y + s * q) : x + s * q))).join(' ')).join('')).join('');
const begun = (put, k, far) => put.map(([n, x, y, s], i) => lines(n).map(({ l, far: d }) => {
  const end = far[i] * d[d.length - 1], out = []; for (let j = 0; j < l.length; j++) { const at = d[j] <= end ? l[j] : mix(l[j - 1], l[j], (end - d[j - 1]) / (d[j] - d[j - 1])); out.push(`${r(k * (x + s * at[0]))} ${r(-k * (y + s * at[1]))}`); if (d[j] > end) break; }
  return 'M' + out.join('L'); }).join('')).join('');

/** A line through points, as much of it as `to` says, from 0 to 1, in the order of its length. */
export const along = (pts, from = 0, to = 1) => {
  if (from <= 0 && to >= 1) return pts;
  const d = [0]; for (let i = 1; i < pts.length; i++) d.push(d[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const a = from * d[d.length - 1], b = to * d[d.length - 1], out = []; if (b <= a) return [];
  for (let i = 1; i < pts.length; i++) { if (d[i] < a || d[i - 1] > b) continue; const q = (x) => mix(pts[i - 1], pts[i], (x - d[i - 1]) / (d[i] - d[i - 1] || 1)); if (!out.length) out.push(q(Math.max(a, d[i - 1]))); out.push(d[i] > b ? q(b) : pts[i]); }
  return out;
};

/** A stage: the whole screen, or a smaller one at (x, y) of `of`, `s` times its size. What is drawn on it is drawn with the same calls. */
export function stage(ui, { of, x = 0, y = 0, s = 1 } = {}) {
  const S = of ? () => of.S() * val(s) : () => UNIT * val(s);
  const X = of ? (u) => of.X(val(x) + u * val(s)) : (u) => SCREEN[0] / 2 + (val(x) + u * val(s)) * UNIT;
  const Y = of ? (v) => of.Y(val(y) + v * val(s)) : (v) => SCREEN[1] / 2 - (val(y) + v * val(s)) * UNIT;
  const px = (w) => () => val(w) * S() / 135;              // a width in pixels of the screen 1080 high
  const poly = (key, pts, { color = WHITE, w = 4, fill = 'none', closed = false, from = 0, to = 1, dash, opacity = 1 } = {}) => ui.path({
    key, fill, stroke: color, strokeWidth: px(w), opacity, ...(dash ? { strokeDasharray: () => { const k = S(); return val(dash).map((v) => r(v * k)).join(' '); } } : {}),
    xy: () => { let p = val(pts); if (val(closed) && p.length) p = [...p, p[0]]; const q = along(p, val(from), val(to)); p = q.length > 1 ? q : [p[0] ?? [0, 99], p[0] ?? [0, 99]]; const out = new Float32Array(p.length * 2); p.forEach(([a, b], i) => { out[2 * i] = X(a); out[2 * i + 1] = Y(b); }); return out; },
  });
  /** A curve (x(t), y(t)) for t from a to b: `of` gives [x, y]. Any number of points, straight into the picture. */
  const curve = (key, f, [a, b], { color = YELLOW, w = 4, n = 400, opacity = 1 } = {}) => ui.path({
    key, fill: 'none', stroke: color, strokeWidth: px(w), opacity,
    xy: () => { const t0 = val(a), t1 = val(b), m = Math.max(2, Math.ceil(val(n))), out = new Float32Array(2 * m), k = S(), ox = X(0), oy = Y(0); for (let i = 0; i < m; i++) { const [u, v] = f(t0 + (t1 - t0) * i / (m - 1)); out[2 * i] = ox + k * u; out[2 * i + 1] = oy - k * v; } return out; },
  });
  const line = (key, a, b, o = {}) => poly(key, () => [val(a), val(b)], o);
  const dashed = (key, a, b, o = {}) => line(key, a, b, { dash: [0.05, 0.05], ...o });
  const shape = (key, pts, { fill = WHITE, opacity = 1 } = {}) => ui.path({ key, fill, stroke: 'none', opacity, d: () => { const p = val(pts); return p.length ? 'M' + p.map(([a, b]) => `${r(X(a))} ${r(Y(b))}`).join('L') + 'Z' : ''; } });
  const circle = (key, { at = [0, 0], r: rad = 1, color = WHITE, w = 4, fill = 'none', opacity = 1, dash, from = 0, to = 1 } = {}) => {
    const ring = () => { const [a, b] = val(at), q = val(rad); return Array.from({ length: 97 }, (_, i) => [a + q * Math.cos(i / 48 * Math.PI), b + q * Math.sin(i / 48 * Math.PI)]); };
    return dash || from !== 0 || to !== 1 ? poly(key, ring, { color, w, fill, opacity, dash, from, to })
      : ui.circle({ key, cx: () => X(val(at)[0]), cy: () => Y(val(at)[1]), r: () => S() * Math.max(0, val(rad)), fill, stroke: color, strokeWidth: px(w), opacity });
  };
  const dot = (key, at, { r: rad = 0.08, color = WHITE, opacity = 1 } = {}) => circle(key, { at, r: rad, fill: color, color: 'none', w: 0, opacity });
  /** From a to b with a tip, as much of it as `to` says. */
  const arrow = (key, a, b, { color = WHITE, w = 4, tip = 0.25, wide, to = 1, opacity = 1 } = {}) => {
    const g = ui.derived(() => { const p = val(a), q = mix(p, val(b), val(to)), l = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1e-9, t = Math.min(val(tip), 0.6 * l), h = (val(wide) ?? val(tip)) / 2 * t / val(tip), u = [(q[0] - p[0]) / l, (q[1] - p[1]) / l], c = [q[0] - t * u[0], q[1] - t * u[1]]; return { p, c, head: l < 1e-6 ? [] : [q, [c[0] - h * u[1], c[1] + h * u[0]], [c[0] + h * u[1], c[1] - h * u[0]]] }; });
    return [poly(key, () => [g().p, g().c], { color, w, opacity }), shape(key + ' tip', () => g().head, { fill: color, opacity })];
  };
  /** Words, or a formula T`…`. `at` is a point of the line they stand on, `size` is an em; `write` from 0 to 1 writes them, letter after letter. */
  const text = (key, content, { at = [0, 0], size = 0.5, align = 'center', color = WHITE, colors = {}, write = 1, opacity = 1 } = {}) => {
    const set = ui.derived(() => setting(val(content))), k = () => S() * val(size) / 1000, where = { x: () => X(val(at)[0]) - ({ left: 0, center: 0.5, right: 1 })[align] * set().w * k(), y: () => Y(val(at)[1]) };
    const name = (p) => p.find((c) => c in colors) ?? '', of = (put, c) => put.filter((q) => name(q[4].split(' ')) === c), all = ['', ...Object.keys(colors)], paint = (c) => colors[c] ?? color;
    const far = typeof write !== 'function' && write >= 1 ? null : ui.derived(() => { const n = set().put.length, lag = Math.min(0.25, 4 / (n + 1)), t = val(write) * (1 + lag * (n - 1)); return val(write) >= 1 ? null : set().put.map((_, i) => clamp(t - i * lag)); });
    const some = (test) => set().put.filter((_, i) => test(far()[i]));
    const done = all.map((c) => ui.path({ key: `${key}${c && ' ' + c}`, ...where, fill: paint(c), stroke: 'none', opacity, d: () => letters(of(far && far() ? some((f) => f >= 1) : set().put, c), k()) }));
    if (!far) return done;
    return [...done, ui.when(() => !!far() && val(write) > 0, () => all.flatMap((c) => [
      ui.path({ key: `${key} ${c} begun`, ...where, fill: 'none', stroke: paint(c), strokeWidth: px(1.6), opacity, d: () => far() ? begun(of(some((f) => f > 0 && f < 1), c), k(), set().put.map((q, i) => [q, far()[i]]).filter(([q, f]) => f > 0 && f < 1 && name(q[4].split(' ')) === c).map(([, f]) => Math.min(1, 2 * f))) : '' }),
      ...[1, 2, 3].map((n) => ui.path({ key: `${key} ${c} fill ${n}`, ...where, fill: paint(c), stroke: 'none', opacity: () => val(opacity) * n / 4, d: () => far() ? letters(of(some((f) => f < 1 && Math.floor((2 * f - 1) * 4) === n), c), k()) : '' })),
    ]))];
  };
  /** Comes and goes as a whole. `make` gives what is in it, and is only asked while it is seen. */
  const fade = (key, opacity, make) => ui.when(() => val(opacity) > 0.001, () => ui.group({ key, opacity: () => clamp(val(opacity)), children: [make()].flat(Infinity) }));
  /** A frame round [x0, y0, x1, y1], drawn from its upper right corner. */
  const box = (key, b, { color = YELLOW, w = 4, to = 1, opacity = 1, fill } = {}) => { const pts = () => { const [x0, y0, x1, y1] = val(b); return [[x1, y1], [x0, y1], [x0, y0], [x1, y0], [x1, y1]]; }; return [...(fill ? [shape(key + ' ground', pts, { fill, opacity })] : []), poly(key, pts, { color, w, to, opacity })]; };
  /** A brace from a to b, its point to the left of the way. Its ends are thin, its middle thick, as in TeX. */
  const brace = (key, a, b, { color = WHITE, depth = 0.2, opacity = 1, to = 1 } = {}) => shape(key, () => {
    const p = val(a), q = val(b), l = Math.hypot(q[0] - p[0], q[1] - p[1]) * val(to), u = Math.atan2(q[1] - p[1], q[0] - p[0]), m = Math.hypot(q[0] - p[0], q[1] - p[1]) / 2, d = val(depth), c = Math.min(d * 1.6, l / 4), one = [], two = [];
    const half = (t) => t < c ? [d * 0.5 * Math.sin(t / c * Math.PI / 2) , 0.06 * d + 0.2 * d * t / c] : t > l / 2 - c ? [d * (1 - 0.5 * Math.sin((l / 2 - t) / c * Math.PI / 2)), 0.06 * d + 0.2 * d * (l / 2 - t) / c] : [d * 0.5, 0.26 * d];
    for (let i = 0; i <= 80; i++) { const e = i / 80, t = (1 - Math.cos(Math.PI * e)) / 2 * l / 2, [h, w] = half(t); one.push([m - l / 2 + t, h + w / 2]); two.push([m - l / 2 + t, h - w / 2]); }
    const ring = [...one, ...[...one].reverse().map(([x, y]) => [2 * m - x, y]), ...two.map(([x, y]) => [2 * m - x, y]), ...[...two].reverse()];
    return ring.map(([x, y]) => [p[0] + x * Math.cos(u) - y * Math.sin(u), p[1] + x * Math.sin(u) + y * Math.cos(u)]);
  }, { fill: color, opacity });
  /** Two axes that cross at `at`. x and y: { from, to, unit, step, small, labels, tip, name }; a value of 1 is `unit` long. */
  const axes = (key, { at, color = GREY, w = 4, x: ax = {}, y: ay = {}, label = 0.38, tick = 0.1, opacity = 1 }) => {
    const o = () => val(at), P = (u, v) => { const [a, b] = o(); return [a + u * val(ax.unit ?? 1), b + v * val(ay.unit ?? 1)]; }, out = [];
    const tickAt = (k, a, b) => line(k, a, b, { color, w, opacity });
    for (const [n, q, across] of [['x', ax, 0], ['y', ay, 1]]) {
      const { from = 0, to = 0, step = 1, small, labels = [], digits = 0, tip = 0.25, past = 0.2, before = 0.2, side = -1, gap = 0.28 } = q; if (to === from) continue;
      const unit = () => val(q.unit ?? 1), on = (v, d = 0) => { const [a, b] = o(), l = v * unit(); return across ? [a + d, b + l] : [a + l, b + d]; }, off = (v, e) => { const p = on(v); p[across] += e; return p; };
      out.push(...(tip ? arrow(`${key} ${n}`, () => off(from, -before), () => off(to, past), { color, w, tip, opacity }) : [line(`${key} ${n}`, () => off(from, -before), () => off(to, past), { color, w, opacity })]));
      const marks = (every, size) => { for (let i = Math.ceil(from / every - 1e-9); i * every <= to + 1e-9; i++) { const v = i * every; if (size < 1 && Math.abs(v / step - Math.round(v / step)) < 1e-6) continue; out.push(tickAt(`${key} ${n} ${size} ${i}`, () => on(v, -tick * size), () => on(v, tick * size))); } };
      marks(step, 1); if (small) marks(small, q.half ?? 0.5);
      for (const v of labels) out.push(...text(`${key} ${n} label ${v}`, v.toFixed(digits).replace('-', '−'), { at: () => across ? [on(v)[0] + side * gap, on(v)[1] - 0.34 * label] : [on(v)[0], on(v)[1] + side * gap - 0.34 * label], size: label, align: across ? (side < 0 ? 'right' : 'left') : 'center', color: q.ink ?? WHITE, opacity }));
      if (q.name) out.push(...text(`${key} ${n} name`, q.name, { size: label, align: 'left', at: q.nameAt, color: q.ink ?? WHITE, opacity }));
    }
    return { items: out, P, graph: (k, f, [a, b], g = {}) => curve(k, (t) => P(t, f(t)), [a, b], g) };
  };
  /** Lines at every unit of [x0, x1, y0, y1], fainter ones between them, and the two axes. */
  const plane = (key, [x0, x1, y0, y1], { at = [0, 0], unit = 1, color = BLUE_D, faint = 0.25, strength = 0.75, w = 2, axis = WHITE, half = true, opacity = 1 } = {}) => {
    const lim = () => { const [a, b, c, d] = [x0, x1, y0, y1].map(val); return { a, b, c, d }; }, grid = (k, every, skip, strong) => ui.path({ key: `${key} ${k}`, fill: 'none', stroke: color, strokeWidth: px(w), opacity: () => val(opacity) * strong, xy: () => { const [a, b] = val(at), q = val(unit), out = [], L = lim(), X0 = X(a + L.a * q), X1 = X(a + L.b * q), Y0 = Y(b + L.c * q), Y1 = Y(b + L.d * q);
      for (let i = Math.ceil(L.a / every); i * every <= L.b; i++) if (!skip(i)) out.push(X(a + i * every * q), Y0, X(a + i * every * q), Y1, NaN, NaN); for (let i = Math.ceil(L.c / every); i * every <= L.d; i++) if (!skip(i)) out.push(X0, Y(b + i * every * q), X1, Y(b + i * every * q), NaN, NaN); return new Float32Array(out); } });
    return [...(half ? [grid('half', 0.5, (i) => i % 2 === 0, faint)] : []), grid('lines', 1, (i) => i === 0, strength), line(`${key} x`, () => [val(at)[0] + val(x0) * val(unit), val(at)[1]], () => [val(at)[0] + val(x1) * val(unit), val(at)[1]], { color: axis, w, opacity }), line(`${key} y`, () => [val(at)[0], val(at)[1] + val(y0) * val(unit)], () => [val(at)[0], val(at)[1] + val(y1) * val(unit)], { color: axis, w, opacity })];
  };
  return { ui, S, X, Y, px, poly, curve, line, dashed, shape, circle, dot, arrow, text, fade, box, brace, axes, plane, inner: (o) => stage(ui, { of: { S, X, Y }, ...o }) };
}
