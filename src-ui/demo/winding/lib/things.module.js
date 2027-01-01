// things: what stands in this scene, each at its place in the film. Everything given may be a number or a function (a signal); M is stage(ui).
import { GREEN, GREY, RED, T, TEAL, WHITE, YELLOW, clamp, mix, setting, val } from 'stage';
import { glyphs } from 'computer modern';
import { signal, wound } from 'machine';
import { ZERO, complexPlane, on, plate } from 'complex';

/** The signal: two beats a second. g.at(t) is its strength, g.mean(winding, seconds) the centre of mass, wound so many turns a second. */
export const g = signal([[0.5, 2]], 0.75);
/** A place of the plane on the screen, in units. */
export { on, ZERO } from 'complex';
/** n times as far from zero as the centre of mass of the first `taken` seconds. */
export const far = (n, winding, taken) => on(g.mean(val(winding), Math.max(0.01, val(taken))).map((v) => val(n) * v));

/** The lines behind everything. */
export const ground = (M) => complexPlane(M, 'plane', { labels: 0 });

/** The signal over time, above. `room`: how many seconds fit in the usual width (4.5 at first), which pushes the axis together. `edge`: how far right the panel goes
 *  (1.378 at first, 7.107 is the edge of the screen). `until`: how many seconds of the curve there are (never less than 4.4 are drawn). `taken`, `lit`: the green part from 0 to `taken`, and how strong it is.
 *  Gives { items, X, Y }: X(t) and Y(v) are places on its axes. */
export const strip = (M, { room = 4.5, edge = 1.378, until = 4.4, taken = 0, lit = 0 } = {}) => {
  const q = () => 4.5 / val(room), X = (t) => -7.107 + q() * (0.263 + 1.8 * t), Y = (v) => 2.644 + 0.478 * v, dim = '#9a9a9a', END = 4.4, e = () => val(edge);
  const narrow = (key, words, x, y) => M.ui.path({ key, fill: WHITE, stroke: 'none', x: () => M.X(-7.107 + q() * (x + 7.107)), y: () => M.Y(y), d: () => { const k = M.S() * 0.223 / 1000; return setting(words).put.map(([n, a]) => glyphs[n].replace(/(-?[\d.]+) (-?[\d.]+)/g, (_, u, v) => `${(q() * k * (a + +u)).toFixed(2)} ${(-k * v).toFixed(2)}`)).join(''); } });
  return { X, Y, items: [
    M.shape('panel', () => [[-7.107, 2.193], [e(), 2.193], [e(), 4], [-7.107, 4]], { fill: '#000000', opacity: 0.89 }), M.box('panel frame', () => [-7.107, 2.193, e(), 4], { color: dim, w: 2 }),
    M.fade('the part that is taken', lit, () => M.shape('part', () => [[X(0), Y(0)], [X(val(taken)), Y(0)], [X(val(taken)), Y(1.5)], [X(0), Y(1.5)]], { fill: '#235049' })),
    M.line('time axis', () => [X(-0.065), Y(0)], () => [X(END), Y(0)], { color: dim, w: 2 }), M.line('height axis', () => [X(0), Y(-0.07)], () => [X(0), Y(2)], { color: dim, w: 2 }),
    M.shape('time tip', () => [[X(END) + 0.148, Y(0)], [X(END), Y(0) + 0.075], [X(END), Y(0) - 0.075]], { fill: GREY }), M.shape('height tip', () => [[X(0), Y(2) + 0.148], [X(0) - 0.075, Y(2)], [X(0) + 0.075, Y(2)]], { fill: GREY }), M.line('one', () => [X(-0.065), Y(1)], () => [X(0.03), Y(1)], { color: dim, w: 2 }),
    ...Array.from({ length: 18 }, (_, i) => M.line(`tick ${i}`, () => [X(i / 4), Y(0) - (i % 4 ? 0.055 : 0.11)], () => [X(i / 4), Y(0) + (i % 4 ? 0.055 : 0.11)], { color: dim, w: 2 })),
    ...[0, 1, 2, 3, 4].map((n) => narrow(`at ${n}`, String(n), -6.9 + 1.8 * n, 2.34)), narrow('time', 'Time', -0.98, 2.34), narrow('intensity', 'Intensity', -6.707, 3.7),
    M.curve('signal', (t) => [X(t), Y(g.at(t))], [0, () => Math.min(Math.max(END, val(until)), (7.107 + 7.107) / 1.8 / q() - 0.146)], { color: YELLOW, n: 700 }),
  ] };
};
/** On the strip: the second from 1 to 2, its two beats in another colour (as much of them as `drawn` says), and the words beside it. They begin at (X(1) + 0.085, 3.556), 0.386 big. */
export const twoBeats = (M, { X, Y }, { drawn = 1, opacity = 1 } = {}) => M.fade('beats', opacity, () => [M.curve('two beats', (t) => [X(t), Y(g.at(t))], [1, () => 1 + Math.max(0.01, val(drawn))], { color: TEAL, n: 200 }), ...[1, 2].map((t) => M.dashed(`second ${t}`, () => [X(t), Y(0)], () => [X(t), 3.94], { color: GREY })), M.text('beats per second', '2 beats per second', { at: () => [X(1) + 0.085, 3.556], size: 0.386, align: 'left' })]);

/** The signal from 0 to `taken` seconds, wound round zero. A long one is drawn so that turns which lie on one another still show as many. */
export const coil = (M, { winding, taken }) => M.curve('wound', (t) => {
  const d = 0.0725 * clamp((val(taken) - 6) / 2.5), at = (t) => on(wound(g, t, val(winding))); if (d < 0.002) return at(t);
  const i = Math.floor(t / d), u = t / d - i, v = 1 - u, p = [0, 1, 2, 3].map((k) => at((i + k / 3) * d)); return [0, 1].map((k) => v ** 3 * p[0][k] + 3 * v * v * u * p[1][k] + 3 * v * u * u * p[2][k] + u ** 3 * p[3][k]);
}, [0, taken], { n: () => 2 + val(taken) * 160 });
/** The centre of mass, a red dot. */
export const centre = (M, { winding, taken, opacity = 1 }) => M.dot('centre', () => far(1, winding, taken), { color: RED, opacity });
/** What makes one look at the centre of mass: a light that falls on it and a ring drawn round it. `t` goes from 0 to 1 once; at both ends there is nothing. */
export const look = (M, { t, winding, taken }) => { const ease = (x) => { const u = clamp(x); return u * u * (3 - 2 * u); }, part = (x, a, b) => clamp((x - a) / (b - a)), at = () => far(1, winding, taken); return [
  M.ui.when(() => val(t) > 0 && val(t) < 0.95, () => M.circle('light', { at: () => mix([0, 0], at(), ease(1.5 * val(t))), r: () => 7 * (1 - part(val(t), 0.1, 0.95)) ** 1.8, fill: '#333333', color: 'none', opacity: () => 0.9 * part(val(t), 0.1, 0.9) })),
  M.fade('ring', () => Math.min(10 * val(t), 5 * (1 - val(t))), () => M.circle('ring', { at, r: 0.14, color: TEAL, w: 3, to: () => clamp(val(t) * 5) }))]; };

/** The formula on the right. `y`: where its line stands (2.74 at first). `division`: how much of 1/(t2-t1) before it is seen. */
const INTEGRAL = T`\class{a}{\frac{1}{t_2-t_1}}\class{b}{\int_{t_1}^{t_2}}\class{c}{g(}\class{d}{t}\class{c}{)}\class{e}{e}^{\class{e}{-}\class{2}{2}\class{p}{\pi}\class{i}{i}\class{f}{f}\class{u}{t}}\class{g}{d}\class{h}{t}`;
const PARTS = [['a', 1.255, WHITE, 0.94], ['b', 1.165, WHITE], ['c', 1.199, WHITE], ['d', 1.212, YELLOW], ['e', 1.212, WHITE], ['2', 1.24, WHITE], ['p', 1.262, WHITE], ['i', 1.3, WHITE], ['f', 1.32, GREEN], ['u', 1.36, YELLOW], ['g', 1.383, WHITE], ['h', 1.373, YELLOW]];
export const formula = (M, { y = 2.74, division = 1 } = {}) => [
  M.shape('formula ground', () => [[2.88, val(y) - 0.55], [6.62, val(y) - 0.55], [6.62, val(y) + 0.78], [2.88, val(y) + 0.78]], { fill: '#000000', opacity: 0.8 }),
  ...PARTS.flatMap(([c, x, color, big = 1]) => M.text(`formula ${c}`, INTEGRAL, { at: () => [x, val(y)], size: 0.5 * big, align: 'left', color: 'none', colors: { [c]: color }, opacity: () => c === 'a' ? clamp(val(division)) : 1 }))];
/** The red cross over the division, drawn from 0 to 1. */
export const strike = (M, { drawn = 1, opacity = 1 } = {}) => M.fade('strike', opacity, () => [[1.311, 3.4, 2.733, 2.311], [1.311, 2.311, 2.733, 3.4]].map(([a, b, c, d], i) => M.line(`strike ${i}`, [a, b], [c, d], { color: RED, w: 6, to: () => clamp((val(drawn) - 0.3 * i) / 0.7) })));
/** The yellow frame round the formula at height `y`, drawn from 0 to 1. */
export const frame = (M, { y = 2.74, drawn = 1 } = {}) => M.ui.when(() => val(drawn) > 0, () => M.poly('frame', () => { const d = val(y) - 2.74; return [[2.8, 3.6 + d], [6.711, 3.6 + d], [6.711, 2.126 + d], [2.8, 2.126 + d], [2.8, 3.6 + d]]; }, { color: YELLOW, to: drawn }));
/** Under it: a brace, and "The actual Fourier transform". */
export const itsName = (M, { drawn = 1, opacity = 1 } = {}) => M.fade('its name', opacity, () => [M.brace('brace', [6.6, 2.02], [2.9, 2.02], { depth: 0.24, to: drawn }), plate(M, 'the actual', 'The actual', { at: [4.69, 1.163] }), plate(M, 'fourier transform', 'Fourier transform', { at: [4.694, 0.563] })]);
