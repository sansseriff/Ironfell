// creatures: letters pi with eyes and arms, who ask and explain, and what they say. Drawn for this lesson in the manner of 3Blue1Brown's.
import { BROWN, WHITE, clamp, ease, mix, part, val } from 'stage';

// A body 1 high from its feet to the top of its bar, its feet on either side of (0, 0). An arm is a curve from its shoulder: [control, control, end, how thick it ends].
const LEFT = { flat: [[-0.55, 0.94], [-0.65, 0.94], [-0.7, 0.94], 0.115], raise: [[-0.62, 0.94], [-0.72, 0.97], [-0.8, 1.1], 0.05], droop: [[-0.7, 0.96], [-0.84, 0.88], [-0.95, 0.68], 0.045], hang: [[-0.7, 0.97], [-0.8, 0.9], [-0.79, 0.72], 0.06], chin: [[-0.84, 1.0], [-0.8, 0.66], [-0.25, 0.77], 0.03], head: [[-0.95, 0.9], [-0.95, 1.22], [-0.52, 1.08], 0.04] };
const RIGHT = Object.fromEntries(Object.entries(LEFT).map(([k, [a, b, c, w]]) => [k, [...[a, b, c].map(([x, y]) => [-0.45 - x, y]), w]]));
const on = (p, a, b, c, t) => { const u = 1 - t; return [0, 1].map((i) => u ** 3 * p[i] + 3 * u * u * t * a[i] + 3 * u * t * t * b[i] + t ** 3 * c[i]); };
/** The outline of a line that is as thick at each point as `w` says, with round ends. */
const thick = (pts, w) => {
  const one = [], two = [], n = pts.length, turn = (i) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(n - 1, i + 1)]; return Math.atan2(b[1] - a[1], b[0] - a[0]); };
  for (let i = 0; i < n; i++) { const t = turn(i) + Math.PI / 2, [x, y] = pts[i], h = w[i] / 2; one.push([x + h * Math.cos(t), y + h * Math.sin(t)]); two.push([x - h * Math.cos(t), y - h * Math.sin(t)]); }
  const cap = (i, from) => Array.from({ length: 7 }, (_, k) => { const t = from - (k + 1) / 8 * Math.PI; return [pts[i][0] + w[i] / 2 * Math.cos(t), pts[i][1] + w[i] / 2 * Math.sin(t)]; });
  return [...one, ...cap(n - 1, turn(n - 1) + Math.PI / 2), ...two.reverse(), ...cap(0, turn(0) - Math.PI / 2)];
};
const arms = (pose) => { const [l, r] = pose.split(' '); return [LEFT[l], RIGHT[r ?? l]]; };
const arm = (p, [a, b, c, end], n = 14) => Array.from({ length: n }, (_, i) => { const t = (i + 1) / n; return [on(p, a, b, c, t), mix(0.12, end, t ** 2)]; });
const legs = [[[[-0.35, 0.9], [-0.27, 0.6], [-0.2, 0.3], [-0.31, 0.07]], [0.05, 0.085, 0.13, 0.15]], [[[-0.1, 0.9], [0.02, 0.55], [0.14, 0.25], [0.3, 0.07]], [0.05, 0.08, 0.125, 0.15]]]
  .map(([[p, a, b, c], w]) => { const ts = Array.from({ length: 15 }, (_, i) => i / 14); return thick(ts.map((t) => on(p, a, b, c, t)), ts.map((t) => on([w[0], 0], [w[1], 0], [w[2], 0], [w[3], 0], t)[0])); });

/**
 * One that stands with its feet about `at`, `height` from them to the top of its bar. `pose` is its left arm and its right, as it is seen: 'flat droop' (the
 * one who explains, at rest), 'raise droop', 'flat chin', 'raise raise', …; of flat raise droop hang chin head. ['flat droop', 'raise droop', t] is t of the way from one to the
 * other. `flip` is its mirror image (those who listen), `look` is where its eyes go, from [-1, -1] to [1, 1], `blink` from 0 to 1, `mouth` 'flat', 'smile', 'sad' or 'open'.
 */
export const creature = (M, key, { at, height = 2.95, color = BROWN, pose = 'flat droop', look = [0, 0], blink = 0, mouth = 'flat', flip = false, opacity = 1 }) => {
  const P = ([x, y]) => { const [a, b] = val(at), h = val(height); return [a + (val(flip) ? -x : x) * h, b + y * h]; }, ui = M.ui;
  const body = ui.derived(() => {
    const p = val(pose), [a, b, t] = Array.isArray(p) ? p : [p, p, 0], one = arms(a), two = arms(b), blend = (i) => mix(one[i], two[i], ease(t));
    const l = arm([-0.45, 0.94], blend(0)).reverse(), r = arm([0, 0.94], blend(1)), all = [...l, [[-0.45, 0.94], 0.12], [[0, 0.94], 0.12], ...r];
    return thick(all.map((q) => q[0]), all.map((q) => q[1]));
  });
  const eye = (k, x) => { const c = () => [x, 1.045 - 0.04 * val(blink)], shut = () => 1 - 0.92 * val(blink), gaze = () => { const [u, v] = val(look), l = Math.max(1, Math.hypot(u, v)); return [x + (val(flip) ? -1 : 1) * 0.034 * u / l, 1.05 + 0.03 * v / l]; };
    const ring = (o, rx, ry) => () => { const [u, v] = o(); return Array.from({ length: 28 }, (_, i) => P([u + rx * Math.cos(i / 14 * Math.PI), v + ry * shut() * Math.sin(i / 14 * Math.PI)])); };
    return [M.shape(`${key} ${k}`, ring(c, 0.066, 0.06)), M.shape(`${key} ${k} pupil`, ring(gaze, 0.032, 0.032), { fill: '#000000', opacity: () => val(blink) > 0.7 ? 0 : 1 }), M.shape(`${key} ${k} glint`, ring(() => { const [u, v] = gaze(); return [u + 0.01, v + 0.012]; }, 0.008, 0.008), { opacity: () => val(blink) > 0.7 ? 0 : 1 })]; };
  const lips = () => { const m = val(mouth), pts = Array.from({ length: 13 }, (_, i) => { const u = i / 6 - 1; return [-0.19 + u * 0.05, 0.925 + (m === 'smile' ? 0.022 * (u * u - 1) : m === 'sad' ? -0.018 * u * u : m === 'open' ? 0.006 : 0)]; }); return m === 'open' ? [...pts, ...pts.map(([x]) => [x, 0.925 - 0.05 * Math.sqrt(1 - ((x + 0.19) / 0.05) ** 2 + 1e-9)]).reverse()] : pts; };
  return M.fade(key, opacity, () => [eye('left eye', -0.33), eye('right eye', -0.11), M.shape(key + ' bar', () => body().map(P), { fill: color }), ...legs.map((l, i) => M.shape(`${key} leg ${i}`, () => l.map(P), { fill: color })),
    M.poly(key + ' mouth', () => lips().map(P), { color: '#000000', w: () => 3.2 * val(height) / 2.95 + 0.6, closed: () => val(mouth) === 'open', fill: () => val(mouth) === 'open' ? '#000000' : 'none' })]);
};

/** What is said, or with `thought` what is thought: an ellipse [x0, y0, x1, y1] that points at `to`, and its lines. `write` from 0 to 1 draws and writes it. */
export const bubble = (M, key, { box, to, lines, size = 0.5, write = 1, opacity = 1, thought = false, w = 3, gap = 0.36, lead = 1.25 }) => {
  const mid = () => { const [a, b, c, d] = val(box); return [(a + c) / 2, (b + d) / 2, (c - a) / 2, (d - b) / 2]; }, drawn = () => part(val(write), 0, 0.45);
  const edge = ui(M, () => { const [x, y, a, b] = mid(), t = val(to), q = Math.atan2((t[1] - y) / b, (t[0] - x) / a); return { q, at: (u) => [x + a * Math.cos(u), y + b * Math.sin(u)], t }; });
  const speech = () => { const { q, at, t } = edge(), h = gap / 2, out = [t]; for (let i = 0; i <= 90; i++) out.push(at(q + h + (2 * Math.PI - 2 * h) * i / 90)); out.push(t); return out; };
  const cloud = () => { const [x, y, a, b] = mid(), n = 11, out = []; for (let i = 0; i < n; i++) for (let k = 0; k < 9; k++) { const u = 2 * Math.PI * (i + k / 9) / n, p = 1 + 0.11 * Math.sin(Math.PI * k / 9) - 0.05; out.push([x + a * p * Math.cos(u), y + b * p * Math.sin(u)]); } out.push(out[0]); return out; };
  const puffs = [[0.25, 0.28], [0.58, 0.17], [0.85, 0.09]].map(([u, r], i) => M.poly(`${key} puff ${i}`, () => { const { q, at, t } = edge(), c = mix(at(q), t, u); return Array.from({ length: 29 }, (_, k) => [c[0] + 1.15 * r * Math.cos(k / 14 * Math.PI), c[1] + 0.62 * r * Math.sin(k / 14 * Math.PI)]); }, { w, to: () => part(val(write), 0.1 * (2 - i), 0.1 * (2 - i) + 0.15) }));
  const rows = () => val(lines), at = (i) => () => { const [x, y] = mid(), n = rows().length; return [x, y + ((n - 1) / 2 - i) * size * lead - 0.3 * size]; };
  return M.fade(key, () => val(write) > 0 ? val(opacity) : 0, () => [M.shape(key + ' ground', thought ? cloud : speech, { fill: '#000000', opacity: () => drawn() }), M.poly(key + ' edge', thought ? cloud : speech, { w, to: drawn }), ...(thought ? puffs : []),
    ...[0, 1, 2, 3].map((i) => M.ui.when(() => i < rows().length, () => M.text(`${key} line ${i}`, () => rows()[i] ?? '', { at: at(i), size, write: () => { const n = rows().length; return part(val(write), 0.3 + 0.6 * i / n, 0.4 + 0.6 * (i + 1) / n); } })))]);
};
const ui = (M, f) => M.ui.derived(f);
