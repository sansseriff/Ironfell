// machine: a signal, the same signal wound round a circle, and where its centre of mass is for each speed of winding.
import { GREY, RED, TEAL, WHITE, YELLOW, clamp, val } from 'stage';

/** A sum of waves, each [height, beats a second], lifted by `base`. at(t), and mean(f): where the centre of mass is, wound f times a second, from 0 to `until`. */
export const signal = (waves, base = 1) => {
  const sinc = (w, T) => Math.abs(w) < 1e-6 ? [T, 0] : [Math.sin(w * T) / w, (Math.cos(w * T) - 1) / w];
  return {
    at: (t) => waves.reduce((v, [a, f, p = 0]) => v + a * Math.cos(2 * Math.PI * f * t + p), val(base)),
    mean: (f, T = 4.4) => { const w = 2 * Math.PI * f, z = sinc(w, T).map((v) => v * val(base)); for (const [a, g] of waves) for (const s of [-1, 1]) { const q = sinc(w + s * 2 * Math.PI * g, T); z[0] += a / 2 * q[0]; z[1] += a / 2 * q[1]; } return [z[0] / T, z[1] / T]; },
  };
};
/** The point of the wound up signal at time t: clockwise from the right. */
export const wound = (g, t, f) => { const a = -2 * Math.PI * f * t, v = g.at(t); return [v * Math.cos(a), v * Math.sin(a)]; };

/** The signal against time. What of it is drawn: from 0 to `until`. */
export const timeGraph = (M, key, { g, at = [-6.415, 1.489], unit = [3, 0.8], until = 4.4, color = YELLOW, labels = [0, 1, 2, 3, 4], top = 1.9, end = 4.4, opacity = 1, w = 4, name = 'Time', up = 'Intensity', nameAt = [9.785, -0.513], upAt = [0.24, 1.74], label = 0.38 }) => {
  const where = (d) => () => { const [a, b] = val(at), [c, e] = val(d); return [a + c, b + e]; }, A = M.axes(key, { at, opacity, label, x: { to: end, unit: unit[0], step: 1, small: 0.25, labels, past: 0.25, name, nameAt: where(nameAt), gap: 0.385 }, y: { to: 2, unit: unit[1], step: 1, past: 0.25, before: 0.1, name: up, nameAt: where(upAt) } });
  return { ...A, items: [...A.items, A.graph(key + ' curve', g.at, [0, until], { color, w, n: () => 2 + 140 * val(until), opacity })], top, at };
};
/** A dashed line on the signal for each full turn. */
export const turns = (M, key, A, f, { top = 1.9, most = 24, end = 4.4, opacity = 1 } = {}) => M.ui.each(() => Array.from({ length: Math.min(most, Math.floor(end * val(f) + 1e-6)) }, (_, i) => i + 1), (n) => `${key} ${n}`, (n, k) => M.dashed(k, () => A.P(n() / val(f), 0), () => A.P(n() / val(f), top), { color: GREY, w: 3, dash: [0.045, 0.045], opacity }));
/** The plane with the circle, and the signal wound on it. */
export const winding = (M, key, { g, f, at = [-4.511, -1.4], unit = 1, span = 2.1, until = 4.4, color = YELLOW, w = 4, opacity = 1, curve = 1, grid = 1, circle = 1 }) => [
  ...M.plane(key, [() => -val(span), span, () => -val(span), span], { at, unit, opacity: () => val(opacity) * val(grid), strength: 0.8, faint: 0.16 }),
  M.circle(key + ' circle', { at, r: circle, w: 2, dash: [0.05, 0.05], opacity: () => val(opacity) * val(grid) }),
  M.curve(key + ' curve', (t) => { const [a, b] = wound(g, t, val(f)), [x, y] = val(at), u = val(unit); return [x + u * a, y + u * b]; }, [0, until], { color, w, n: () => 2 + val(until) * 70 * (3 + val(f)), opacity: () => val(opacity) * val(curve) }),
];
export const centre = (M, key, { g, f, at = [-4.511, -1.4], unit = 1, until = 4.4, color = RED, r = 0.08, opacity = 1 }) => M.dot(key, () => { const [a, b] = g.mean(val(f), val(until)), [x, y] = val(at), u = val(unit); return [x + u * a, y + u * b]; }, { color, r, opacity });
/** How far to the right the centre of mass is, for each winding up to `f`. */
export const spectrum = (M, key, { g, f, at = [-0.644, -1.57], unit = [1.4, 1.794], box = [-1.867, -3.744, 6.875, 0.733], color = RED, title = 'x-coordinate for center of mass', until = 4.4, low = -1, high = 1, labels = [-1, -0.5, 0, 0.5, 1], ends = 5, opacity = 1, dot = true, part: of = 0, from = 0, frame = 1 }) => {
  const A = M.axes(key, { at, color: TEAL, opacity, x: { to: ends, unit: unit[0], labels: Array.from({ length: ends }, (_, i) => i + 1), past: 0.25, name: 'Frequency', nameAt: [at[0] + 5.6, at[1] - 0.9], gap: 0.385 }, y: { from: low, to: high, unit: unit[1], step: 0.5, labels, digits: 1, past: 0.25, before: 0, gap: 0.24 } });
  const v = (x) => g.mean(x, val(until))[of];
  return { ...A, items: [...M.box(key + ' frame', box, { color: TEAL, w: 4, opacity: () => val(opacity) * 0.75, to: frame }), ...A.items, ...(title ? M.text(key + ' title', title, { at: [(at[0] + 0.54), at[1] + 1.78], align: 'left', size: 0.427, color, opacity }) : []),
    A.graph(key + ' curve', v, [from, f], { color, w: 4, n: () => 2 + 120 * (val(f) - val(from)), opacity }), ...(dot ? [M.dot(key + ' dot', () => A.P(val(f), v(val(f))), { r: 0.05, opacity: () => val(opacity) * (val(f) > 0.001 ? 1 : 0) })] : [])] };
};
/** "0.50 cycles/second". */
export const speed = (M, key, f, { at = [-2.27, 0.38], size = 0.5, digits = 2, opacity = 1, color = WHITE, ink = WHITE, unit = 'cycles/second' } = {}) => [
  ...M.text(key, () => clamp(val(f), -99, 99).toFixed(digits).replace('-', '−'), { at, size, align: 'left', opacity, color }), ...M.text(key + ' unit', unit, { at: () => [val(at)[0] + size * 2.13, val(at)[1]], size, align: 'left', opacity, color: ink })];
