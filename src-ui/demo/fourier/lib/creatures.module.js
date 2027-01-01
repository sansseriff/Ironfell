// creatures: letters pi with eyes and arms, who ask and explain, and what they say. Drawn for this lesson in the manner of 3Blue1Brown's.
import { BROWN, clamp, ease, mix, part, val } from 'stage';

/** The colours of the three who listen. */
export const LISTENERS = ['#209fce', '#156d8b', '#50bae0'];

// A body is 1 high from its feet to the top of its bar and stands about (0, 0). A part is a few points that a smooth line runs between: it is pulled to each of them and touches the middle
// of the way from one to the next. All kinds of a part have as many points, so that any can become any other. An arm goes from the bar to its hand and back, the left one from below, the right one from above.
const LEFT = {
  flat: [[-0.33, 0.875], [-0.45, 0.875], [-0.52, 0.875], [-0.683, 0.872], [-0.683, 1], [-0.52, 0.997], [-0.45, 0.997], [-0.33, 0.997]],
  raise: [[-0.33, 0.873], [-0.5, 0.933], [-0.62, 1.003], [-0.685, 1.083], [-0.635, 1.143], [-0.53, 1.053], [-0.4, 0.998], [-0.2, 0.993]],
  speak: [[-0.33, 0.875], [-0.45, 0.875], [-0.61, 0.87], [-0.7, 0.93], [-0.72, 1.085], [-0.61, 0.997], [-0.45, 0.997], [-0.33, 0.997]],
  long: [[-0.33, 0.893], [-0.45, 0.893], [-0.52, 0.893], [-0.668, 0.89], [-0.668, 1.013], [-0.52, 1.009], [-0.45, 1.009], [-0.33, 1.009]],
  lean: [[-0.33, 0.885], [-0.45, 0.885], [-0.55, 0.885], [-0.655, 0.875], [-0.61, 1.018], [-0.52, 1.012], [-0.45, 1.012], [-0.33, 1.012]],
  square: [[-0.33, 0.876], [-0.45, 0.876], [-0.6, 0.87], [-0.69, 0.92], [-0.69, 1.015], [-0.62, 1.002], [-0.52, 0.998], [-0.33, 0.998]],
  blunt: [[-0.33, 0.875], [-0.45, 0.875], [-0.61, 0.868], [-0.69, 0.92], [-0.69, 1.05], [-0.62, 1.025], [-0.52, 0.99], [-0.33, 0.995]],
  wave: [[-0.33, 0.877], [-0.45, 0.878], [-0.62, 0.868], [-0.65, 0.99], [-0.78, 1.09], [-0.68, 1.085], [-0.54, 1], [-0.33, 0.995]],
  down: [[-0.33, 0.885], [-0.45, 0.887], [-0.522, 0.869], [-0.591, 0.861], [-0.56, 1.012], [-0.45, 1.009], [-0.4, 1.01], [-0.33, 1.01]],
  short: [[-0.33, 0.896], [-0.4, 0.896], [-0.46, 0.896], [-0.59, 0.893], [-0.59, 1.026], [-0.46, 1.023], [-0.4, 1.023], [-0.33, 1.023]],
  ear: [[-0.33, 0.896], [-0.58, 0.885], [-0.71, 0.97], [-0.75, 1.06], [-0.62, 1.085], [-0.525, 1.11], [-0.66, 1.01], [-0.33, 1.023]],
  fist: [[-0.33, 0.895], [-0.52, 0.895], [-0.62, 0.91], [-0.73, 1], [-0.765, 1.07], [-0.69, 1.06], [-0.6, 1.01], [-0.33, 1.012]],
};
const RIGHT = {
  droop: [[0.05, 0.997], [0.26, 0.997], [0.375, 0.877], [0.465, 0.74], [0.528, 0.663], [0.47, 0.655], [0.42, 0.74], [0.33, 0.86], [0.22, 0.875], [0.12, 0.875], [0.05, 0.875]],
  hang: [[0.05, 0.997], [0.23, 0.997], [0.355, 0.925], [0.432, 0.81], [0.44, 0.665], [0.385, 0.66], [0.365, 0.78], [0.3, 0.875], [0.2, 0.877], [0.12, 0.875], [0.05, 0.875]],
  sway: [[0.05, 1], [0.19, 0.987], [0.31, 0.89], [0.405, 0.75], [0.45, 0.61], [0.385, 0.61], [0.33, 0.74], [0.24, 0.865], [0.17, 0.877], [0.12, 0.875], [0.05, 0.875]],
  raise: [[0.05, 1], [0.21, 0.995], [0.31, 1.05], [0.35, 1.15], [0.44, 1.17], [0.46, 1.06], [0.37, 0.94], [0.25, 0.885], [0.17, 0.878], [0.11, 0.875], [0.05, 0.875]],
  offer: [[0.05, 0.997], [0.21, 0.995], [0.31, 1.01], [0.335, 1.075], [0.395, 1.11], [0.43, 1.04], [0.37, 0.95], [0.25, 0.88], [0.17, 0.875], [0.11, 0.875], [0.05, 0.875]],
  up: [[0.05, 0.994], [0.22, 0.99], [0.28, 1.04], [0.24, 1.125], [0.315, 1.14], [0.326, 0.965], [0.265, 0.877], [0.2, 0.875], [0.15, 0.875], [0.1, 0.875], [0.05, 0.875]],
  wave: [[0.05, 0.995], [0.2, 0.985], [0.28, 1.09], [0.36, 1.1], [0.45, 1.09], [0.34, 1.06], [0.29, 0.93], [0.2, 0.875], [0.15, 0.875], [0.1, 0.875], [0.05, 0.875]],
  chin: [[0.05, 1.009], [0.205, 1.012], [0.285, 0.9], [0.265, 0.745], [0.1, 0.737], [-0.09, 0.787], [-0.142, 0.872], [-0.035, 0.822], [0.148, 0.81], [0.19, 0.895], [0.05, 0.885]],
  cheek: [[0.05, 1.023], [0.205, 1.028], [0.274, 0.9], [0.235, 0.735], [0.11, 0.762], [-0.03, 0.81], [-0.085, 0.9], [0.05, 0.86], [0.165, 0.835], [0.18, 0.898], [0.05, 0.896]],
  head: [[0.05, 1.009], [0.17, 1], [0.185, 1.09], [0.08, 1.16], [-0.03, 1.08], [-0.01, 1.17], [0.1, 1.203], [0.215, 1.11], [0.217, 0.917], [0.13, 0.893], [0.05, 0.893]],
  curl: [[0.05, 1.012], [0.2, 1.02], [0.3, 0.94], [0.4, 0.8], [0.25, 0.765], [0.12, 0.755], [0.03, 0.76], [0.15, 0.785], [0.25, 0.82], [0.23, 0.888], [0.05, 0.885]],
  tuck: [[0.05, 1], [0.205, 1.006], [0.29, 0.92], [0.37, 0.82], [0.29, 0.73], [0.2, 0.65], [0.12, 0.67], [0.2, 0.73], [0.265, 0.82], [0.22, 0.88], [0.05, 0.877]],
  ear: [[0.05, 1.023], [0.2, 1.02], [0.255, 1.02], [0.17, 1.06], [0.11, 1.115], [0.21, 1.115], [0.3, 1.06], [0.345, 0.97], [0.29, 0.895], [0.15, 0.896], [0.05, 0.896]],
  fist: [[0.05, 1.013], [0.23, 1.01], [0.34, 0.995], [0.4, 1.06], [0.46, 1.17], [0.475, 1.09], [0.43, 0.97], [0.33, 0.92], [0.22, 0.892], [0.12, 0.895], [0.05, 0.895]],
};
const LEG = {
  stand: [[-0.343, 0.95], [-0.301, 0.71], [-0.275, 0.47], [-0.298, 0.24], [-0.376, 0.07], [-0.323, -0.005], [-0.228, -0.008], [-0.178, 0.13], [-0.166, 0.33], [-0.216, 0.6], [-0.288, 0.95]],
  lift: [[-0.334, 0.95], [-0.292, 0.71], [-0.266, 0.47], [-0.289, 0.24], [-0.359, 0.075], [-0.324, 0.035], [-0.204, 0.07], [-0.159, 0.13], [-0.157, 0.33], [-0.207, 0.6], [-0.279, 0.95]],
  bend: [[-0.345, 0.94], [-0.31, 0.72], [-0.35, 0.53], [-0.385, 0.35], [-0.32, 0.02], [-0.27, -0.03], [-0.17, -0.01], [-0.21, 0.17], [-0.29, 0.34], [-0.255, 0.62], [-0.29, 0.94]],
  plumb: [[-0.335, 0.94], [-0.3, 0.72], [-0.32, 0.45], [-0.35, 0.22], [-0.365, 0.05], [-0.32, 0], [-0.22, 0], [-0.2, 0.12], [-0.235, 0.33], [-0.24, 0.62], [-0.28, 0.94]],
};
const OTHER = {
  stand: [[-0.035, 0.95], [0.045, 0.64], [0.12, 0.33], [0.19, 0.09], [0.245, -0.008], [0.325, -0.008], [0.36, 0.06], [0.29, 0.2], [0.15, 0.51], [0.075, 0.72], [0.015, 0.95]],
  plumb: [[-0.02, 0.95], [0.003, 0.66], [0.02, 0.4], [0.035, 0.1], [0.045, -0.02], [0.17, -0.02], [0.19, 0.06], [0.145, 0.21], [0.11, 0.42], [0.07, 0.74], [0.02, 0.95]],
};
// A pose is its left and right arm, its legs, how far its feet come up, and its face: how high the lids of its eyes are and how square (2 is round) and how far they frown, and of its mouth the middle, half the width, how far its corners are up, how far it is open, how far its right corner is up, its wave, and how much further open it is on the right.
const POSES = {
  rest: ['flat', 'droop', 'stand', 'stand', 0, [1.12, 1.12, 2], [-0.147, 0.913, 0.057]],
  glad: ['flat', 'droop', 'stand', 'stand', 0, [1.12, 1.12, 2], [-0.137, 0.916, 0.072, 0.026]],
  raise: ['raise', 'droop', 'lift', 'stand', 0.01, [1.125, 1.116, 2], [-0.208, 0.905, 0.029]],
  ask: ['flat', 'raise', 'lift', 'stand', 0.018, [1.12, 1.12, 2], [-0.04, 0.919, 0.029]],
  speak: ['speak', 'hang', 'stand', 'stand', 0, [1.12, 1.12, 2], [-0.133, 0.924, 0.063, 0, 0.026, 0.004, 0, 1]],
  cheer: ['speak', 'up', 'stand', 'stand', 0.01, [1.12, 1.12, 2], [-0.131, 0.93, 0.059, 0, 0.03]],
  welcome: ['blunt', 'offer', 'stand', 'stand', 0, [1.12, 1.12, 2], [-0.14, 0.92, 0.058, -0.006, 0.024]],
  invite: ['wave', 'wave', 'stand', 'stand', 0.005, [1.115, 1.112, 2], [-0.145, 0.915, 0.053, 0.016, 0, -0.022]],
  hesitate: ['speak', 'sway', 'stand', 'stand', 0, [1.123, 1.095, 2], [-0.057, 0.92, 0.028, 0, 0.012, 0.004]],
  ponder: ['down', 'chin', 'stand', 'stand', -0.011, [1.107, 1.105, 3.6], [-0.063, 0.926, 0.036]],
  doubt: ['short', 'cheek', 'stand', 'stand', -0.021, [1.105, 1.108, 4], [-0.058, 0.935, 0.037, 0.01, 0, 0.006]],
  puzzled: ['long', 'head', 'stand', 'stand', 0.045, [1.116, 1.088, 2.2], [-0.055, 0.94, 0.037, -0.008, 0.002, 0.006]],
  sure: ['lean', 'curl', 'bend', 'plumb', 0, [1.112, 1.112, 2.8], [-0.0625, 0.922, 0.036, 0.012, 0.004]],
  folded: ['square', 'tuck', 'plumb', 'plumb', 0, [1.114, 1.111, 2.6], [-0.05, 0.917, 0.041, 0, 0.004]],
  sceptic: ['blunt', 'tuck', 'bend', 'plumb', 0.01, [1.126, 1.105, 2.2], [-0.134, 0.922, 0.044, -0.018, 0.003, 0.008]],
  ears: ['ear', 'ear', 'stand', 'stand', -0.018, [1.104, 1.104, 4], [-0.105, 0.937, 0.047, 0, 0, 0, 0.006]],
  cross: ['fist', 'fist', 'stand', 'stand', 0.01, [1.108, 1.108, 2.4, 0.016], [-0.098, 0.935, 0.053, -0.018]],
};
/** The smooth closed line that some points pull. */
const smooth = (pts) => pts.flatMap((c, i) => { const a = mix(pts.at(i - 1), c, 0.5), b = mix(c, pts[(i + 1) % pts.length], 0.5); return [0, 0.2, 0.4, 0.6, 0.8].map((t) => mix(mix(a, c, t), mix(c, b, t), t)); });
const full = (l, n) => [...l, ...Array(n - l.length).fill(0)];
const parts = (name) => { const p = POSES[name]; if (!p) throw new Error(`No pose ${name}. There are ${Object.keys(POSES).join(', ')}.`); const [l, r, a, b, up, eyes, mouth] = p, stood = (leg) => leg.map(([x, y]) => [x * (1 - 1.2 * up * (1 - y)), y + up * (1 - y)]); return [[...LEFT[l], ...RIGHT[r]], stood(LEG[a]), stood(OTHER[b]), full(eyes, 4), full(mouth, 8)]; };

/** An arm on its way from one kind to another: the sides of its outline turn and grow, and so it curls and never folds into itself. */
const curl = (a, b, t) => {
  const sides = (q) => { let last = 0; return q.slice(1).map(([x, y], i) => { const u = x - q[i][0], v = y - q[i][1], turn = Math.atan2(v, u) - last; last += turn - 2 * Math.PI * Math.round(turn / 2 / Math.PI); return [Math.hypot(u, v), last]; }); };
  const way = mix(sides(a), sides(b), t), out = [mix(a[0], b[0], t)]; for (const [l, w] of way) { const [x, y] = out.at(-1); out.push([x + l * Math.cos(w), y + l * Math.sin(w)]); }
  const end = mix(a.at(-1), b.at(-1), t), off = end.map((v, k) => v - out.at(-1)[k]), all = way.reduce((v, [l]) => v + l, 0); let far = 0; return out.map((q, i) => { far += i ? way[i - 1][0] : 0; return q.map((v, k) => v + off[k] * far / all); });
};
const between = (a, b, t) => { const n = LEFT.flat.length; return [[...mix(a[0].slice(0, n), b[0].slice(0, n), t), ...curl(a[0].slice(n), b[0].slice(n), t)], ...mix(a.slice(1), b.slice(1), t)]; };

/**
 * One that stands with its feet about `at`, `height` from them to the top of its bar. `pose` is one of POSES, with the eyes and the mouth that go with it, or several and how far it is from one to the next: ['rest', 'raise', 'speak', 1.5] is half way from raise to speak.
 * It faces left, as the one who explains; `flip` is its mirror image, for those who listen. `look` is where its eyes go on the screen, from [-1, -1] to [1, 1], `blink` from 0 to 1 shuts them.
 */
export const creature = (M, key, { at, height = 2.674, color = BROWN, pose = 'rest', look = [-1, 0], blink = 0, flip = false, opacity = 1 }) => {
  const side = flip ? -1 : 1, P = ([x, y]) => { const [a, b] = val(at), h = val(height); return [a + side * x * h, b + y * h]; };
  const now = M.ui.derived(() => { const p = [val(pose)].flat(); if (p.length === 1) return parts(p[0]); const t = clamp(p.at(-1), 0, p.length - 2), i = Math.min(Math.floor(t), p.length - 3); return between(parts(p[i]), parts(p[i + 1]), ease(t - i)); }), shape = (name, pts, o) => M.shape(`${key} ${name}`, () => pts().map(P), o);
  const eye = (i, x) => {
    const lid = () => { const e = now()[3], low = 0.94 + 0.015 * e[2], ry = (mix(e[i], 1.01, val(blink)) - low) / 2; return [low + ry, ry]; };
    const pupil = () => { const [y, ry] = lid(), [u, v] = val(look), l = Math.max(1, Math.hypot(u, v)); return [x + side * 0.05 * u / l, y + Math.min(0.055, ry - 0.005) * v / l, 0.031 * clamp(ry / 0.05)]; };
    const round = (o, r, n = 24) => Array.from({ length: n }, (_, k) => [o[0] + r * Math.cos(2 * Math.PI * k / n), o[1] + r * Math.sin(2 * Math.PI * k / n)]);
    return [shape(`eye ${i}`, () => { const [y, ry] = lid(), [, , n, frown] = now()[3]; return round([0, 0], 1, 40).map(([c, s]) => { const f = (v) => Math.sign(v) * Math.abs(v) ** (2 / n); return [x + 0.0765 * f(c), y + ry * f(s) + (s > 0 ? frown * (i ? c : -c) * s : 0)]; }); }),
      shape(`pupil ${i}`, () => { const [u, v, r] = pupil(); return round([u, v], r); }, { fill: '#000000' }), shape(`glint ${i}`, () => { const [u, v, r] = pupil(); return round([u + 0.35 * r, v + 0.48 * r], 0.28 * r, 12); })];
  };
  const mouth = () => { const [x, y, half, bend, open, tilt, wave, lean] = now()[4], line = Array.from({ length: 17 }, (_, k) => { const u = k / 8 - 1; return [x + half * u, y + bend * u * u + tilt * u + wave * Math.sin(Math.PI * u), open * (1 - Math.abs(u) ** (3 + 9 * lean)) * (1 + lean * u) / (1 + 0.3 * lean)]; }); return [...line.map(([a, b]) => [a, b + 0.006]), ...line.reverse().map(([a, b, o]) => [a, b - 0.006 - o])]; };
  return M.fade(key, opacity, () => [eye(0, -0.254), eye(1, -0.034), ...['bar', 'leg', 'other leg'].map((name, i) => shape(name, () => smooth(now()[i]), { fill: color })), shape('mouth', mouth, { fill: '#000000' })]);
};
/** Three who listen and one who explains, each in its place: what `creature` is told of them. */
export const classroom = (M, listeners, speaker) => [...listeners.map((o, i) => creature(M, `listener ${i}`, { at: [-5.522 + 2.754 * i, -3.474], height: 2.111, color: LISTENERS[i], flip: true, ...o })), creature(M, 'speaker', { at: [5.244, -3.489], ...speaker })];

// A cloud with its tail to the left: where its bumps meet, and its puffs: how far on the way to what it points at (across, up), and how big.
const CLOUD = [[0.92, -0.09], [0.85, 0.39], [0.56, 0.7], [0.16, 0.87], [-0.3, 0.88], [-0.685, 0.69], [-0.94, 0.17], [-0.755, -0.45], [-0.39, -0.77], [0.135, -0.92], [0.71, -0.67]], PUFFS = [[0.535, 0.675, 0.167], [0.77, 0.895, 0.098], [1, 1, 0.051]];
/**
 * What is said, or with `thought` what is thought: an ellipse [x0, y0, x1, y1], its lines, and the point `to` it points at. Its tail leaves it below (or above), a little towards that point, or at
 * `from`, in degrees round the ellipse. `write` from 0 to 1 draws it, from its tail round, and writes the lines; `drawn` says how much of its edge is there, if not that.
 */
export const bubble = (M, key, { box, to, lines, size = 0.5, write = 1, drawn = () => part(val(write), 0.07, 0.5), opacity = 1, thought = false, from }) => {
  const mid = () => { const [a, b, c, d] = val(box); return [(a + c) / 2, (b + d) / 2, (c - a) / 2, (d - b) / 2]; };
  const speech = () => {
    const [x, y, a, b] = mid(), tip = val(to), up = tip[1] > y ? 1 : -1, side = tip[0] > x ? 1 : -1, q = from === undefined ? up * (Math.PI / 2 - side * 0.17) : val(from) * Math.PI / 180, turn = tip[0] > x ? -1 : 1, h = 0.105;
    return [q - turn * h, null, ...Array.from({ length: 91 }, (_, i) => q + turn * (h + (2 * Math.PI - 2 * h) * i / 90))].map((u) => u === null ? tip : [x + a * Math.cos(u), y + b * Math.sin(u)]);
  };
  const cloud = () => { const [x, y, a, b] = mid(), side = val(to)[0] > x ? -1 : 1; return CLOUD.flatMap((p, i) => { const q = CLOUD[(i + 1) % CLOUD.length], c = [0, 1].map((k) => 0.65 * (p[k] + q[k])); return [0, 1, 2, 3, 4, 5, 6, 7, 8].map((k) => mix(mix(p, c, k / 8), mix(c, q, k / 8), k / 8)); }).map(([u, v]) => [x + side * a * u, y + b * v]); };
  const puff = ([u, v, r], i) => M.poly(`${key} puff ${i}`, () => { const [x, y, a] = mid(), [p, q] = val(to); return Array.from({ length: 41 }, (_, k) => [mix(x, p, u) + r * a * Math.cos(k / 20 * Math.PI), mix(y, q, v) + r * a / 2 * Math.sin(k / 20 * Math.PI)]); }, { w: 3, to: () => Math.max(1e-4, part(val(drawn), 0, 0.5)) });
  const edge = M.ui.derived(thought ? cloud : speech), n = () => val(lines).length, line = (i) => M.text(`${key} line ${i}`, () => val(lines)[i] ?? '', { size, at: () => { const [x, y] = mid(); return [x, y + (((n() - 1) / 2 - i) * 1.17 - 0.37) * val(size)]; }, write: () => part(val(write), 0.35 * i, 1 - 0.35 * (n() - 1 - i)) });
  return M.fade(key, () => val(write) > 0 ? val(opacity) : 0, () => [M.shape(key + ' ground', edge, { fill: '#000000', opacity: () => part(val(drawn), 0.75, 1) }), M.poly(key + ' edge', edge, { w: 3, closed: thought, to: () => Math.max(1e-4, val(drawn)) }), ...(thought ? PUFFS.map(puff) : []), [0, 1, 2].map((i) => M.ui.when(() => i < n(), () => line(i)))]);
};
