// complex: the plane of complex numbers over the whole screen, the signal in a panel above it, the signal wound on the plane, the arrow e^(xi), and the formulas.
// Each takes a stage M and gives items, so M.inner({ x, y, s }) draws the same small. Numbers of the plane become places on the stage with `on`.
import { GREEN, GREY, RED, T, WHITE, YELLOW, mix, setting, val } from 'stage';
import { signal, wound } from 'machine';

/** Where 0 is, and how long 1 is. */
export const ZERO = [-1, -1], ONE = 2, END = 4.4;
/** The place of a + bi. */
export const on = ([a, b]) => [ZERO[0] + ONE * a, ZERO[1] + ONE * b];
/** The signal of these chapters: two beats a second, always above zero. */
export const beats = () => signal([[0.5, 2]], 0.75);

/** Words or a formula on a black ground, which keeps the lines of the plane away from them. */
export const plate = (M, key, content, o = {}) => {
  const size = () => val(o.size ?? 0.5) / 1000, box = () => { const s = setting(val(content)), [x, y] = val(o.at), k = size(), l = x - { left: 0, center: 0.5, right: 1 }[o.align ?? 'center'] * s.w * k; return [l - 0.02, y - s.down * k, l + s.w * k + 0.02, y + s.up * k]; };
  return [M.shape(key + ' ground', () => { const [a, b, c, d] = box(); return [[a, b], [c, b], [c, d], [a, d]]; }, { fill: '#000000', opacity: () => 0.8 * val(o.opacity ?? 1) * (typeof o.write === 'function' ? Math.min(1, 4 * o.write()) : 1) }), ...M.text(key, content, o)];
};

const many = (from, to, step, skip) => Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step).filter((v) => !skip(v));
/** The plane. `labels` from 0 to 1 are its numbers, `circle` the dashed circle of radius 1. */
export const complexPlane = (M, key, { labels = 1, circle = 1 } = {}) => {
  const grid = (xs, ys) => [...xs.flatMap((x) => [[x, -4], [x, 4], [NaN, NaN]]), ...ys.flatMap((y) => [[-7.12, y], [7.12, y], [NaN, NaN]])];
  const number = (name, content, z) => M.text(`${key} ${name}`, content, { at: () => { const [x, y] = on(z); return [x + 0.09, y - 0.267]; }, size: 0.245, align: 'left', opacity: labels });
  return [
    M.poly(key + ' half', grid(many(-6, 7, 2, () => false), many(-2, 4, 2, () => false)), { color: '#1f2f33', w: 2 }),
    M.poly(key + ' lines', grid(many(-7, 7, 2, (x) => x === -1), many(-3, 3, 2, (y) => y === -1)), { color: '#58bbd0', w: 3.8 }),
    M.line(key + ' real', [-7.12, -1], [7.12, -1]), M.line(key + ' imaginary', [-1, -4], [-1, 4]),
    M.circle(key + ' circle', { at: ZERO, r: ONE, w: 4, dash: [0.1, 0.1], opacity: circle }),
    ...[-3, -2, -1, 0, 1, 2, 3, 4].map((n) => number(n, String(n).replace('-', '−'), [n, 0])), number('2i', '2𝑖', [0, 2]), number('i', '𝑖', [0, 1]), number('-i', '−𝑖', [0, -1]),
  ];
};

/**
 * The signal above left. Gives { items, P }: P(t, v) is a place on its axes. `w` is how thick its curve is, `until` how much of it there is,
 * `name` from 0 to 1 writes g(t), `marked` from 0 to 1 draws the time from beginning to end along the axis.
 */
export const panel = (M, key, { g, w = 4, until = END, color = YELLOW, name = 0, marked = 0, opacity = 1 }) => {
  const box = [-7.107, 1.893, 2.795, 4], dim = '#7d7d7d', small = { size: 0.272, color: WHITE };
  const A = M.axes(key, { at: [-6.8, 2.418], color: dim, w: 2, tick: 0.14, label: 0.272, x: { to: END, unit: 2.1, step: 1, small: 0.25, tip: 0, past: 0, before: 0.14, labels: [0, 1, 2, 3, 4], gap: 0.267 }, y: { to: 2, unit: 0.567, step: 10, small: 1, tip: 0, past: 0, before: 0.07 } });
  const tip = (k, [x, y], [u, v]) => M.shape(`${key} ${k} tip`, [[x + 0.18 * u, y + 0.18 * v], [x + 0.09 * v, y + 0.09 * u], [x - 0.09 * v, y - 0.09 * u]], { fill: GREY });
  return { P: A.P, items: [M.fade(key + ' panel', opacity, () => [
    M.shape(key + ' ground', [[box[0], box[1]], [box[2], box[1]], [box[2], box[3]], [box[0], box[3]]], { fill: '#000000', opacity: 0.89 }), ...M.box(key + ' frame', box, { color: dim, w: 2 }),
    ...A.items, tip('time', A.P(END, 0), [1, 0]), tip('height', A.P(0, 2), [0, 1]),
    ...M.text(key + ' time', 'Time', { ...small, at: [0.051, 2.057], align: 'left' }), ...M.text(key + ' intensity', 'Intensity', { ...small, at: [-6.63, 3.643], align: 'left' }),
    M.line(key + ' marked', A.P(0, 0), () => A.P(END * val(marked), 0), { color: YELLOW, opacity: () => val(marked) > 0 ? 1 : 0 }),
    A.graph(key + ' curve', g.at, [0, until], { color, w, n: () => 2 + 140 * val(until) }),
    ...M.text(key + ' name', T`g(t)`, { at: [-2.178, 3.5], color: YELLOW, write: typeof name === 'function' ? name : () => name }),
  ])] };
};

/** The signal wound on the plane `f` times a second, clockwise, from 0 to `until`. */
export const windOn = (M, key, { g, f, until = END, color = YELLOW, w = 4, opacity = 1 }) => M.curve(key, (t) => on(wound(g, t, val(f))), [0, until], { color, w, opacity, n: () => 2 + val(until) * 70 * (3 + val(f)) });
/** Its centre of mass. */
export const middle = (M, key, { g, f, color = RED, opacity = 1 }) => M.dot(key, () => on(g.mean(val(f))), { color, r: 0.08, opacity });

/** The arrow to e^(xi), `long` times as long as 1, and what it is called. */
export const exponential = (M, key, { x, long = 1, called = 1, opacity = 1 }) => {
  const tip = () => on([val(long) * Math.cos(val(x)), val(long) * Math.sin(val(x))]), e = () => { const a = val(x) + 0.065, [u, v] = on([1.107 * Math.cos(a), 1.107 * Math.sin(a)]); return [u - 0.144, v - 0.14]; };
  return [...M.arrow(key, ZERO, tip, { color: GREEN, w: 6.5, opacity }), M.fade(key + ' called', () => val(opacity) * val(called), () => [
    ...plate(M, key + ' e', '𝑒', { at: e, size: 0.64, align: 'left', color: GREEN }), ...plate(M, key + ' x', () => val(x).toFixed(2).replace('-', '−') + '𝑖', { at: () => { const [u, v] = e(); return [u + 0.25, v + 0.29]; }, size: 0.365, align: 'left', color: GREEN })])];
};

const COLORS = { f: RED, t: YELLOW };
/**
 * e to the 2πift, its e at `at`. `minus`, `f` and `g` from 0 to 1 are the minus sign, the frequency and the signal before it: the others make room.
 * A size other than 1 is made with M.inner.
 */
export const rotation = (M, key, { at, minus = 0, f = 1, g = 0, k = 0, opacity = 1 }) => {
  const E = () => { const [x, y] = val(at); return [x, y]; }, X = (d) => () => { const [x, y] = E(); return [x + 0.243 + d(), y + 0.204]; }, room = () => 0.25 * val(minus), o = { size: 0.355, align: 'left', colors: COLORS, opacity };
  return [
    ...plate(M, key + ' e', '𝑒', { at: E, align: 'left', opacity }),
    ...plate(M, key + ' minus', '−', { ...o, at: X(() => 0.5 * room() - 0.13), opacity: () => val(opacity) * val(minus) }),
    ...plate(M, key + ' 2pi i', T`2\pi\,i`, { ...o, at: X(room) }),
    ...plate(M, key + ' f', T`\class{f}{f}`, { ...o, at: X(() => room() + 0.6), opacity: () => val(opacity) * val(f) }),
    ...plate(M, key + ' t', T`\class{t}{t}`, { ...o, at: X(() => room() + 0.59 + 0.215 * val(f)) }),
    ...plate(M, key + ' g', T`g(t)`, { at: () => { const [x, y] = E(); return [x - 0.87, y + 0.045]; }, align: 'left', color: YELLOW, opacity: () => val(opacity) * val(g) }),
    M.ui.when(() => val(k) > 0, () => ['k', 'k2'].map((n, i) => M.text(`${key} ${n}`, T`k`, { at: () => { const [x, y] = E(); return i ? X(() => room() + 0.925)().map((v, j) => v - 0.03 * j) : [x - 0.325, y - 0.01]; }, size: i ? 0.15 : 0.23, align: 'left', color: YELLOW, opacity: () => val(opacity) * val(k) }))),
  ];
};
/** Where the e of the whole integral stands, and the frame round it. */
export const WHOLE = [4.637, 0.822], ROUND = [1.06, 0.29, 6.72, 1.76];
/** 1/(t₂ − t₁) ∫ … dt: what stands about the rotation. `write` lets it come. */
export const integral = (M, key, { write = 1, opacity = 1 } = {}) => [
  ...plate(M, key + ' share', T`\frac{1}{t_2-t_1}`, { at: [1.878, 0.84], opacity, write }), ...plate(M, key + ' sign', T`\int_{t_1}^{t_2}`, { at: [2.74, 0.84], align: 'left', opacity, write }),
  ...plate(M, key + ' dt', T`dt`, { at: [6.2, 0.763], align: 'left', opacity, write })];
/** The whole of it, as it stands at the end of this chapter. */
export const transform = (M, key, { opacity = 1 } = {}) => [...integral(M, key, { opacity }), ...rotation(M, key + ' rotation', { at: WHOLE, minus: 1, g: 1, opacity })];
