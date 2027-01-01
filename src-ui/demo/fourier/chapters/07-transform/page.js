// From the formula for the centre of mass to the Fourier transform: what is left out, what that does to a signal that lasts, and the whole of it once more.
import { BLUE, BLUE_E, GREEN, GREY, PINK, RED, TEAL, T, WHITE, YELLOW, clamp, ease, mix, part, setting, stage } from 'stage';
import { signal, wound, winding as small, speed } from 'machine';
import { ZERO, END, ROUND, beats as twoBeats, complexPlane, exponential, middle, on, panel, plate, rotation, transform, windOn } from 'complex';
import { creature, bubble } from 'creatures';
import { glyphs } from 'computer modern';

// Two formulas in parts, each part where it stands on the screen: [part, how far right, colour].
const INTEGRAL = T`\class{a}{\frac{1}{t_2-t_1}}\class{b}{\int_{t_1}^{t_2}}\class{c}{g(}\class{d}{t}\class{c}{)}\class{e}{e}^{\class{e}{-}\class{2}{2}\class{p}{\pi}\class{i}{i}\class{f}{f}\class{u}{t}}\class{g}{d}\class{h}{t}`;
const WHOLE = T`\class{a}{\hat{g}(}\class{f}{f}\class{a}{)}\class{b}{=}\class{c}{\int_{t_1}^{t_2}}\class{d}{g(}\class{t}{t}\class{d}{)}\class{e}{e}^{\class{e}{-}\class{2}{2}\class{p}{\pi}\class{i}{i}\class{r}{f}\class{u}{t}}\class{g}{dt}`;
const WHOLE_PARTS = [['a', -3.206, WHITE], ['f', -3.199, RED], ['b', -3.167, WHITE], ['c', -3.17, WHITE], ['d', -3.121, WHITE], ['t', -3.107, YELLOW], ['e', -3.11, WHITE], ['2', -3.084, WHITE], ['p', -3.058, WHITE], ['i', -3.005, WHITE], ['r', -2.977, RED], ['u', -2.928, YELLOW], ['g', -2.909, WHITE]];
// The parts of the other, and with which step of building it they come.
const PARTS = [['a', 1.255, WHITE, 5, 0.94], ['b', 1.165, WHITE, 5], ['c', 1.199, WHITE, 4], ['d', 1.212, YELLOW, 4], ['e', 1.212, WHITE, 1], ['2', 1.24, WHITE, 1], ['p', 1.262, WHITE, 1], ['i', 1.3, WHITE, 1], ['f', 1.32, GREEN, 3], ['u', 1.36, YELLOW, 2], ['g', 1.383, WHITE, 5], ['h', 1.373, YELLOW, 5]];
const BOXES = [[0.756, 2.459, 2.741, 3.193], [0.756, 2.459, 2.741, 3.193], [-0.244, 2.319, 2.733, 3.185], [-1.363, 1.963, 3.304, 3.496]];
const TELLER = ['flat droop', 'raise droop', 'flat hang', 'flat droop', 'flat droop'], GUIDE = ['flat droop', 'raise droop', 'flat chin', 'flat droop'];
const between = (poses, v) => { const i = clamp(Math.floor(v), 0, poses.length - 2); return [poses[i], poses[i + 1], v - i]; };

defineModel((inputs, ui) => {
  const { centred, listeners, built, attending, raised, saying, teller, machine, winding, struck, boxed, called, spot, vector, scaled, copies, taken, lit, room, opened, beats, matched, corner, asking, puzzled, summary, named, plot, transformed, framed, wrapped, reading, given, center, pointed, real, imaginary, guide, below, part: said, turning, angle, rate, multiplied, hand, sampled } = inputs;
  const M = stage(ui), size = () => mix(mix(1, 0.3406, corner()), 0.627, below()), W = M.inner({ x: () => -4.526 * corner(), y: () => mix(2.396 * corner(), -1.033, below()), s: size });
  const g = twoBeats(), h = signal([[0.5, 2], [0.5, 3]], 1), LONG = 4.5, earlier = () => 1 - summary();
  const pieces = (K, key, content, parts, o) => parts.map(([c, x, color, when, big = 1]) => K.text(`${key} ${c}`, content, { at: () => [x + (o.x?.(c) ?? 0), o.y()], size: o.size * big, align: 'left', color: 'none', colors: { [c]: color }, opacity: () => o.opacity?.(when, c) ?? 1 }));
  const light = (K, key, x, at) => K.ui.when(() => x() > 0 && x() < 0.95, () => K.circle(key, { at: () => mix([0, 0], at(), ease(1.5 * x())), r: () => 7 * (1 - part(x(), 0.1, 0.95)) ** 1.8, fill: '#333333', color: 'none', opacity: () => 0.9 * part(x(), 0.1, 0.9) }));
  const halfway = (key, at, size_, text, colors, opacity = 1) => W.text(key, text, { at, size: size_, align: 'left', colors, opacity });

  // The signal above, on an axis that is pushed together to make room for more of it.
  const q = () => 4.5 / room(), X = (t) => -7.107 + q() * (0.263 + 1.8 * t), Y = (v) => 2.644 + 0.478 * v, edge = () => mix(1.378, 7.107, opened()), dim = '#9a9a9a';
  const narrow = (key, words, x, y) => ui.path({ key, fill: WHITE, stroke: 'none', x: () => W.X(-7.107 + q() * (x() + 7.107)), y: () => W.Y(y), d: () => { const k = W.S() * 0.223 / 1000; return setting(words).put.map(([n, a]) => glyphs[n].replace(/(-?[\d.]+) (-?[\d.]+)/g, (_, u, v) => `${(q() * k * (a + +u)).toFixed(2)} ${(-k * v).toFixed(2)}`)).join(''); } });
  const graph = (key, color, a, b, o) => W.curve(key, (t) => [X(t), Y(g.at(t))], [a, b], { color, n: 700, ...o });
  const axis = () => [
    W.shape('panel', () => [[-7.107, 2.193], [edge(), 2.193], [edge(), 4], [-7.107, 4]], { fill: '#000000', opacity: 0.89 }), W.box('panel frame', () => [-7.107, 2.193, edge(), 4], { color: dim, w: 2 }),
    W.fade('the part that is taken', lit, () => ui.when(() => taken() !== END, () => W.shape('part', () => [[X(0), Y(0)], [X(taken()), Y(0)], [X(taken()), Y(1.5)], [X(0), Y(1.5)]], { fill: '#235049' }))),
    W.line('time axis', () => [X(-0.065), Y(0)], () => [X(END), Y(0)], { color: dim, w: 2 }), W.line('height axis', () => [X(0), Y(-0.07)], () => [X(0), Y(2)], { color: dim, w: 2 }),
    W.shape('time tip', () => [[X(END) + 0.148, Y(0)], [X(END), Y(0) + 0.075], [X(END), Y(0) - 0.075]], { fill: GREY }), W.shape('height tip', () => [[X(0), Y(2) + 0.148], [X(0) - 0.075, Y(2)], [X(0) + 0.075, Y(2)]], { fill: GREY }), W.line('one', () => [X(-0.065), Y(1)], () => [X(0.03), Y(1)], { color: dim, w: 2 }),
    ...Array.from({ length: 18 }, (_, i) => W.line(`tick ${i}`, () => [X(i / 4), Y(0) - (i % 4 ? 0.055 : 0.11)], () => [X(i / 4), Y(0) + (i % 4 ? 0.055 : 0.11)], { color: dim, w: 2 })),
    ...[0, 1, 2, 3, 4].map((n) => narrow(`at ${n}`, String(n), () => -6.9 + 1.8 * n, 2.34)), narrow('time', 'Time', () => -0.98, 2.34), narrow('intensity', 'Intensity', () => -6.707, 3.7),
    graph('signal', YELLOW, 0, () => Math.min(Math.max(END, taken()), (7.107 + 7.107) / 1.8 / q() - 0.146)),
  ];
  // A long signal is bent in pieces, each a little inside its arc, so that turns which lie on one another still show as many.
  const turned = (t) => {
    const d = 0.0725 * clamp((taken() - 6) / 2.5), at = (t) => on(wound(g, t, winding())); if (d < 0.002) return at(t);
    const i = Math.floor(t / d), u = t / d - i, v = 1 - u, p = [0, 1, 2, 3].map((k) => at((i + k / 3) * d)); return [0, 1].map((k) => v ** 3 * p[0][k] + 3 * v * v * u * p[1][k] + 3 * v * u * u * p[2][k] + u ** 3 * p[3][k]);
  };
  const laid = () => copies() % 2;
  const mean = ui.derived(() => g.mean(winding(), Math.max(0.01, taken()))), far = (n) => on(mean().map((v) => n * v));
  const box = (K, key, [x0, y0, x1, y1], color, to) => K.poly(key, [[x0, y1], [x1, y1], [x1, y0], [x0, y0], [x0, y1]], { color, to });
  const theMachine = () => [
    axis(),
    W.fade('beats', beats, () => [graph('two beats', TEAL, 1, () => 1 + Math.max(0.01, beats())), ...[1, 2].map((t) => W.dashed(`second ${t}`, () => [X(t), Y(0)], () => [X(t), 3.94], { color: GREY })), W.text('beats per second', '2 beats per second', { at: () => [X(1) + 0.085, 3.556], size: 0.386, align: 'left' })]),
    light(W, 'light', spot, () => far(1)), W.curve('wound', turned, [0, taken], { n: () => 2 + taken() * 160 }),
    W.fade('ring', () => Math.min(10 * spot(), 5 * (1 - spot())), () => W.circle('ring', { at: () => far(1), r: 0.14, color: TEAL, w: 3, to: () => clamp(spot() * 5) })),
    W.dot('centre', () => far(1), { color: RED, opacity: () => 1 - 0.5 * vector() }),
    W.fade('vector', vector, () => W.arrow('to the centre', ZERO, () => far(mix(1, taken(), scaled())), { color: RED, w: 7, tip: 0.22 })),
    // One arrow for each second. At every whole even number of `copies` there are none, at every odd one they lie one behind the other.
    W.fade('copies', () => Math.min(20 * laid(), 2 - laid()), () => ui.each(() => Array.from({ length: Math.min(8, Math.round(taken())) - 1 }, (_, i) => i + 1), (n) => 'copy ' + n, (n, key) => W.arrow(key, () => far(n() * Math.min(1, laid())), () => far(n() * Math.min(1, laid()) + 1), { color: () => ui.mix(RED, TEAL, clamp(laid() * 1.5)), w: 6, tip: 0.2 }))),
    speed(W, 'speed', winding, { at: [2.605, -0.695], color: GREEN }),
    ui.when(() => matched() > 0 && matched() < 1, () => W.text('matched', '2', { at: () => mix([X(1) + 0.085, 3.556], [2.605, -0.695], matched()), size: () => mix(0.386, 0.5, matched()), align: 'left' })),
    W.fade('fraction out', () => 1 - 2 * opened(), () => [[1.311, 3.4, 2.733, 2.311], [1.311, 2.311, 2.733, 3.4]].map(([a, b, c, d], i) => W.line(`strike ${i}`, [a, b], [c, d], { color: RED, w: 6, to: () => part(struck(), 0.3 * i, 0.7 + 0.3 * i) })),
    ),
    W.fade('the name of it', () => called() * (1 - 1.5 * opened()), () => [W.brace('brace', [6.6, 2.02], [2.9, 2.02], { depth: 0.24, to: called }), plate(W, 'the actual', 'The actual', { at: [4.69, 1.163] }), plate(W, 'fourier transform', 'Fourier transform', { at: [4.694, 0.563] })]),
  ];
  const slid = () => mix(mix(0.266, 2.74, raised()), 0.74, opened());
  const formula = () => [
    W.fade('formula ground', machine, () => W.shape('ground', () => [[2.88, slid() - 0.55], [6.62, slid() - 0.55], [6.62, slid() + 0.78], [2.88, slid() + 0.78]], { fill: '#000000', opacity: 0.8 })),
    pieces(W, 'formula', INTEGRAL, PARTS, { size: 0.5, y: slid, x: (c) => -3.437 * (1 - raised()) - (c === 'u' ? 0.23 * (1 - clamp(built() - 2)) : 0), opacity: (when, c) => clamp(built() - when + 1) * (c === 'a' ? 1 - 2 * opened() : 1) }),
    ui.when(() => boxed() > 0, () => W.poly('box', () => { const d = slid() - 2.74; return [[2.8, 3.6 + d], [6.711, 3.6 + d], [6.711, 2.126 + d], [2.8, 2.126 + d], [2.8, 3.6 + d]]; }, { color: YELLOW, to: boxed })),
  ];

  // What was there before: the centre of mass and its formula, the arrow that turns, the signal times that, and points on it.
  const drawn = () => Math.max(hand(), sampled() > 0 || centred() > 0 ? END : 0), pink = () => clamp(4 * sampled()) * clamp(2 - sampled());
  const samples = (key, at, r) => ui.points({ key, diameter: () => 2 * r * W.S(), color: PINK, xy: () => { const n = 440, out = new Float32Array(2 * n); for (let i = 0; i < n; i++) { const [a, b] = at(END * i / (n - 1)); out[2 * i] = W.X(a); out[2 * i + 1] = W.Y(b); } return out; } });
  const before = () => [
    W.fade('the product', () => Math.max(centred(), multiplied()), () => {
      const A = panel(W, 'before', { g, name: 1, w: () => centred() > 0 ? 2 : 4 }), P = (t) => A.P(t, g.at(t)), C = (t) => on(wound(g, t, 0.2));
      return [A.items,
        windOn(W, 'product', { g, f: 0.2, until: drawn, w: () => centred() > 0 ? 2 : 4, opacity: () => 1 - 0.4 * clamp(4 * sampled()) }),
        W.fade('the hand', () => centred() > 0 ? 0 : 1 - clamp(4 * sampled()), () => [W.arrow('hand above', () => A.P(hand(), 0), () => P(hand()), { w: 6, tip: 0.2 }), W.arrow('hand', ZERO, () => C(hand()), { color: GREEN, w: 7, tip: 0.24 }), rotation(W, 'product of', { at: [2.106, 1.317], minus: 1, g: 1 })]),
        W.fade('samples', pink, () => [samples('samples above', P, 0.06), W.curve('signal over it', P, [0, END], { w: 3 }), samples('samples', (t) => mix(P(t), C(t), part(sampled(), 0.45, 1)), 0.06)]),
        W.fade('mean of samples', () => clamp(4 * sampled()), () => [plate(W, 'mean', T`\frac{1}{N}\sum_{k=1}^{N}`, { at: [2.2, 0.91], align: 'left' }), rotation(W, 'sample', { at: [4.6, 0.809], minus: 1, g: 1, k: 1 })]),
      ]; }),
    W.fade('the arrow', () => turning() * (1 - multiplied()), () => [
      plate(W, 'complex plane', 'Complex plane', { at: [0, 3.15] }), plate(W, 'frequency', () => ({ time: 'Time', any: 'Frequency' })[rate()] ?? T`f=1/10`, { at: [2.162, 2.31], color: () => rate() === 'time' ? YELLOW : RED }), W.arrow('this is it', [2.162, 2.12], [2.162, 1.79], { color: RED, w: 5, tip: 0.13 }), rotation(W, 'turning', { at: [1.22, 1.258], f: () => rate() === 'time' ? 0 : 1 }), exponential(W, 'e', { x: angle })]),
    W.fade('the centre of it', centred, () => [W.arrow('from the formula', [1, 0.95], [-1.04, -1.02], { color: RED, w: 7, tip: 0.25 }), middle(W, 'middle', { g, f: 0.2 }), W.box('round', ROUND, { color: RED }), transform(W, 'integral'), creature(W, 'asks', { at: [5.26, -3.3], height: 2.785, color: BLUE_E, pose: 'flat chin', look: [-1, -0.2] })]),
  ];

  // The summary.
  const A = W.axes('intensity over time', { at: [-6.415, 1.489], tick: 0.2, label: 0.37, x: { to: LONG, unit: 1.2, small: 0.5, past: 0.25, before: 0.2, labels: [0, 1, 2, 3, 4], gap: 0.385, name: 'Time', nameAt: [-1.19, 0.985] }, y: { to: 2, unit: 0.8, step: 10, small: 1, past: 0.25, before: 0.1, name: 'Intensity', nameAt: [-6.62, 3.511] } });
  const B = W.axes('over frequency', { at: [2.111, 1.504], color: TEAL, label: 0.37, x: { to: 5, unit: 1, tip: 0, past: 0, before: 0.2, labels: [1, 2, 3, 4], gap: 0.385, name: 'Frequency', nameAt: [4.953, 0.607] }, y: { from: -2, to: 2, unit: 0.75, labels: [-2, 0, 2], digits: 1, past: 0.24, before: 0, gap: 0.24 } });
  const F = (f) => h.mean(f, LONG).map((v) => LONG * v), onB = (f, v) => B.P(f, Math.min(3.34, v)), onA = (t) => A.P(t, h.at(t)), middleAt = ui.derived(() => { const [a, b] = F(reading()); return [-4.511 + a, -1.4 + b]; });
  const G = T`g(\class{t}{t})`, HAT = T`\hat{g}(\class{f}{f})`, FRAMES = { time: [GREEN, [-1.26, 0.88, -0.28, 1.34]], frequency: [RED, [4.84, 0.4, 6.72, 0.96]], name: [TEAL, [3.56, 2.5, 4.66, 3.2]], hat: [TEAL, [3.64, 2.9, 3.97, 3.2]] };
  const theSummary = () => [
    A.items, A.graph('g', h.at, [0, LONG], { color: GREEN, n: 700 }), ui.when(() => named() > 0, () => halfway('g of t', () => mix([0, 1], [-4.101, 3.473], named()), 0.5, G, { t: GREEN }, named)),
    W.fade('over frequency', plot, () => B.items),
    ui.when(() => transformed() > 0, () => [
      W.curve('real part', (u) => mix(onA(LONG * u), onB(5 * u, F(5 * u)[0]), transformed()), [0, 1], { color: () => ui.mix(GREEN, RED, clamp(transformed())), n: 1100 }),
      halfway('g hat', () => mix(mix([-4.101, 3.473], [3.66, 2.732], transformed()), [-2.17, -0.512], given()), 0.5, HAT, { f: RED }), light(W, 'light on the name', () => summary() === 1 ? spot() : 0, () => [4.2, 2.9])]),
    ui.when(() => imaginary() > 0, () => W.curve('imaginary part', (f) => onB(f, F(f)[1]), [0, () => 5 * imaginary()], { color: BLUE, n: 1100 })),
    ui.when(() => real() > 0, () => W.text('real part of', T`\text{Real part of }\hat{g}(\class{f}{f})`, { at: [2.935, 2.732], align: 'left', colors: { f: RED }, write: real })),
    ui.when(() => framed() !== 'none', () => W.box('frame', () => FRAMES[framed()]?.[1] ?? [0, 0, 0, 0], { color: () => FRAMES[framed()]?.[0] ?? WHITE, w: 3 })),
    W.fade('wound small', () => 1.6 * wrapped(), () => [small(W, 'small', { g: h, f: reading, curve: 0 }),
      W.curve('wire', (t) => { const [a, b] = wound(h, t, reading()); return mix(onA(t), [-4.511 + a, -1.4 + b], wrapped()); }, [0, LONG], { color: GREEN, w: 2.5, n: 1400 })]),
    ui.when(() => wrapped() === 1, () => W.dot('where', () => onB(reading(), F(reading())[0]), { r: 0.05 })),
    W.fade('value', center, () => [W.dot('value', middleAt, { color: RED }), ui.when(() => pointed() > 0, () => W.arrow('this value', [-2.39, -0.49], middleAt, { color: RED, w: 5, to: pointed }))]),
    creature(W, 'guide', { at: [5.35, -3.63], height: 2.8, pose: () => between(GUIDE, guide()), look: () => guide() > 1.5 && guide() < 2.5 ? [-0.3, 0.8] : [-1, 0], mouth: () => guide() > 2.5 ? 'smile' : 'flat' }),
  ];

  const LISTENERS = [['#219fd0', -5.55, 1], ['#166c88', -2.785, 0], ['#50b9df', -0.037, 2]];
  return { scene: [
    M.fade('the class', () => corner() > 0 ? 1 : listeners(), () => [
      ...LISTENERS.map(([color, x, turn], i) => creature(M, 'listener ' + i, { at: [x - 0.05, -3.52], height: 2.19, color, flip: true, pose: () => puzzled() > 0 ? ['flat droop', 'flat head', clamp(puzzled() - turn)] : ['flat droop', 'flat chin', clamp(attending() * 1.4 - 0.2 * i)], look: [-1, 0.1] })),
      creature(M, 'teller', { at: [5.33, -3.48], height: 2.66, pose: () => between(TELLER, teller()), look: [-1, 0], mouth: () => teller() > 1.5 && teller() < 2.5 ? 'open' : teller() > 3.5 ? 'smile' : 'flat' }),
      bubble(M, 'last thing', { box: [0.593, 0.215, 4.096, 2.015], to: [3.844, -0.496], lines: ['Just one final', 'distinction.'], size: 0.456, lead: 1.17, write: saying }),
      bubble(M, 'again', { box: [-1.904, -0.104, 3.77, 2.444], to: [-1.489, -1.111], lines: ['Hang on, go over', 'that again?'], size: 0.51, lead: 1.18, gap: 0.3, write: asking })]),
    M.fade('the whole formula', () => clamp(20 * below()), () => pieces(M, 'whole', WHOLE, WHOLE_PARTS, { size: 0.6, y: () => 2.584 })),
    ui.when(() => said() > 0, () => M.box('part of it', () => { const i = Math.min(2, Math.floor(said())); return mix(BOXES[i], BOXES[i + 1], said() - i); }, { to: said })),

    // The window: the whole screen, or a picture of it in a corner or below.
    ui.when(() => size() < 0.999, () => W.shape('window', [[-7.11, -4], [7.11, -4], [7.11, 4], [-7.11, 4]], { fill: '#000000' })),
    W.fade('plane', () => earlier() * Math.max(centred(), machine(), turning()), () => complexPlane(W, 'plane', { labels: () => Math.max(centred(), turning()) })),
    W.fade('before', () => earlier() * Math.max(centred(), turning()), before),
    W.fade('the machine', () => earlier() * machine(), theMachine),
    W.fade('the formula', () => earlier() * clamp(built()), formula),
    W.fade('the summary', summary, theSummary),
    ui.when(() => size() < 0.999, () => W.box('window frame', [-7.11, -4, 7.11, 4], { color: WHITE, w: () => 6 / size() })),
  ] };
});
