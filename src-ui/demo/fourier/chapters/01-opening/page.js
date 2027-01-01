// What is to come: the finished machine for a signal of two beats, those who listen, a chord and its notes, and where else the idea is at home.
import { BLUE, BROWN, GREEN, GREY, PINK, RED, TEAL, T, WHITE, YELLOW, clamp, ease, mix, part, stage, val, width } from 'stage';
import { signal, spectrum, timeGraph, turns, wound } from 'machine';
import { bubble, creature } from 'creatures';

const LISTENERS = ['#209fce', '#136e8b', '#50bae0'], LIGHT = [[0, 0], [0.6, 0], [0.89, 0.28], [1.2, 0.62], [1.35, 1], [1.6, 1]];
const light = (r) => { const i = LIGHT.findIndex(([x]) => x > r), [[a, u], [b, v]] = [LIGHT[i - 1], LIGHT[i]]; return mix(u, v, (r - a) / (b - a)); };
const NOTES = [['D294', 1.4, 0.175, PINK, 0.926, 0.304], ['A440', 2.1, 0.175, YELLOW, -0.37, 0.296], ['F349', 1.678, 0.16, TEAL, -1.622, 0.259], ['C523', 2.518, 0.172, RED, -2.919, 0.259]];
const SUBJECTS = ['Extracting frequencies from sound', 'Uncertainty principle', 'Riemann Zeta function and primes', 'Differential equations'];

defineModel((inputs, ui) => {
  const { showing, eye, credit, winding, hand, audience, puzzled, transform, sure, sigh, heard, topics, flower } = inputs;
  const M = stage(ui), on = (what, make) => ui.when(() => showing() === what, make);

  // An eye that opens from its rim inwards, a quarter of it brown.
  const ring = (i) => { const r = 1.49 - i * 0.03, open = () => part(1.49 - 0.885 * eye() ** 1.7, r + 0.015, r - 0.015), o = { n: 60, w: () => 5 * open() + 0.01, opacity: () => eye() > 0 ? light(r) * clamp(open() * 3) : 0 };
    return [['blue', -Math.PI, Math.PI / 2, '#7ec4e8'], ['brown', Math.PI / 2, Math.PI, '#96562a']].map(([k, a, b, color]) => M.curve(`${k} ${i}`, (u) => [r * Math.cos(u), r * Math.sin(u)], [a, b], { ...o, color })); };

  // The machine at work. The hand goes round on it once it has been wound, and the rest of the plot is known then.
  const g = signal([[0.5, 2], [0.5, 3]], 1.1), at = [-4.615, -1.333], U = 0.8, A = timeGraph(M, 'signal', { g, color: GREEN });
  const S = spectrum(M, 'plot', { g, f: winding, unit: [1.4, 1.8], title: '' }), there = (f) => { const [x, y] = f(); return [at[0] + U * x, at[1] + U * y]; }, going = () => part(hand(), 0, 0.1);
  const machine = () => [
    ...A.items, turns(M, 'turn', A, winding, { end: 4.55 }), M.text('name', T`\class{two}{\text{2 Hz}}+\class{three}{\text{3 Hz}}`, { at: [0.185, 3.459], size: 0.53, color: GREEN, colors: { two: PINK, three: YELLOW } }),
    M.plane('plane', [-2.5, 2.5, -2.69, 2.69], { at, unit: U, strength: 0.8, faint: 0.16 }), M.shape('under the speed', [[-6.63, 0.33], [-2.6, 0.33], [-2.6, 0.83], [-6.63, 0.83]], { fill: '#000000', opacity: 0.75 }),
    M.circle('circle', { at, r: U, w: 2, dash: [0.05, 0.05] }), M.curve('wound', (t) => there(() => wound(g, t, winding())), [0, 4.4], { color: GREEN, n: () => 400 + 400 * winding() }),
    M.dot('centre', () => there(() => g.mean(winding())), { color: RED, r: 0.08 }),
    M.text('speed', () => winding().toFixed(2), { at: [-6.62, 0.393], size: 0.48, align: 'left' }), M.text('unit', 'cycles/second', { at: [-5.55, 0.444], size: 0.495, align: 'left' }),
    M.fade('rest of the plot', going, () => S.graph('rest', (f) => g.mean(f)[0], [winding, 5], { color: RED, n: 500 })), S.items,
    M.text('title', 'x-coordinate of center of mass', { at: [1.11, -0.83], size: 0.382, align: 'left', color: RED }),
    M.fade('hand', going, () => [M.arrow('hand on the plane', at, () => there(() => wound(g, hand(), winding())), { w: 6 }), M.arrow('hand on the signal', () => A.P(hand(), 0), () => A.P(hand(), g.at(hand())), { w: 6 })]),
  ];

  // Those who listen. A copy of the signal goes over and becomes its transform.
  const wave = signal([[1, 2], [1, 3]], 0), over = () => ease(transform()), here = () => audience() <= 1 ? audience() : 1 - part(audience(), 1, 1.29);
  const sent = (t) => { const u = over(); return [mix(-6.615, 1.607, u) + t, mix(2.585 + 0.245 * wave.at(t), 2.452 + wave.mean(t, 5)[0], u)]; };
  // They stand narrower than the kit draws them, and draw themselves in a little when they think.
  const slim = (at, k) => { const f = (pts) => () => { const [x0] = val(at); return val(pts).map(([x, y]) => [x0 + (x - x0) * val(k), y]); }; return { ...M, shape: (key, pts, o) => M.shape(key, f(pts), o), poly: (key, pts, o) => M.poly(key, f(pts), o) }; };
  const person = (key, { at, k, ...more }) => creature(slim(at, k), key, { at, ...more });
  const listener = (i, think, arm, more) => person(`listener ${i}`, { at: () => [-5.56 + 2.755 * i, -3.5 + 0.08 * think()], height: () => 2.13 - 0.07 * think(), k: () => 0.93 - 0.08 * think(), color: LISTENERS[i], flip: true, pose: () => ['flat droop', arm, think()], ...more });
  // The words are written while the cloud round them is drawn. A line of no length is an error, so no edge is ever without some.
  const begun = { ...M, poly: (key, pts, o) => M.poly(key, pts, { ...o, to: () => Math.max(1e-4, val(o.to)) }) };
  const thought = (key, words, at, size, write, drawn, more) => [bubble(begun, key, { ...more, lines: [], thought: true, write: drawn }), M.text(key + ' words', words, { at, size, write, opacity: more.opacity ?? 1 })];
  const asks = () => Math.min(part(puzzled(), 0.3, 0.8), 1 - part(sure(), 0.08, 0.5)), knows = () => part(sure(), 0.08, 0.5);
  const class_ = () => [
    M.text('Fourier Transform', 'Fourier Transform', { at: [0, 3.326], size: 0.588 }),
    M.curve('wave', (t) => [-6.615 + t, 2.585 + 0.245 * wave.at(t)], [0, 5], { color: BLUE }),
    M.fade('sent', () => transform() > 0 ? 1 : 0, () => [M.curve('transform', sent, [0, 5], { color: () => ui.mix(BLUE, RED, over()) }), M.arrow('becomes', [-1.363, 2.622], [1.378, 2.622], { w: 6, to: over, opacity: over })]),
    listener(0, () => 0, 'flat droop', { look: [0.9, 0.6] }),
    listener(1, asks, 'flat head', { look: () => asks() > 0.5 ? [0.3, 1] : [0.9, 0.6] }),
    listener(2, () => 0.8 * knows(), 'flat chin', { look: () => knows() > 0.5 ? [0.9, 0.5] : [0, 1], mouth: () => knows() > 0.5 ? 'smile' : 'flat' }),
    person('speaker', { at: [5.28, -3.5], k: () => 0.917 - 0.05 * sigh(), height: 2.68, pose: () => ['flat droop', 'flat chin', 0.5 * sigh()], look: () => sigh() > 0.5 ? [-1, 0] : [-0.9, 0.7] }),
    thought('question', "What’s that?", [0.526, 0.526], 0.5, puzzled, () => 0.5 * puzzled() ** 4, { box: [-1.72, -0.2, 2.87, 1.74], to: [-1.9, -1.17], opacity: () => 1 - part(sure(), 0.16, 0.5) }),
    thought('answer', 'Pssht, I got this', [-3.24, 0.654], 0.513, sure, () => 0.75 * sure() ** 1.5, { box: [-5.84, -0.14, -0.7, 1.86], to: [-0.45, -1.16] }),
  ];

  // A chord and the notes in it, with a line that runs over them as they are heard.
  const swell = (t) => 1 / ((1 + Math.exp(3.6 * (1.5 - t))) * (1 + Math.exp(3.6 * (t - 8.5)))), note = ([, f, a]) => (t) => a * swell(t) * Math.cos(2 * Math.PI * f * t), chord = (t) => NOTES.reduce((v, n) => v + note(n)(t), 0);
  const strip = (key, f, y, up, s, o) => {
    const [x, from] = [-6.415, y - up], tick = (k, a, b) => M.line(`${key} ${k}`, a, b, { color: GREY });
    return [M.line(key + ' time', [x - 0.2, from], [x + 10, from], { color: GREY }), M.line(key + ' up', [x, from - s], [x, from + s], { color: GREY }),
      ...[-1, -0.5, 0.5, 1].map((v) => tick(`mark ${v}`, [x - 0.1, from + v * s], [x + 0.1, from + v * s])), ...Array.from({ length: 10 }, (_, i) => tick(`second ${i}`, [x + i + 1, from - 0.05 * s], [x + i + 1, from + 0.05 * s])),
      M.dashed(key + ' rest', [x, y], [x + 10, y], { w: 1.5, dash: [0.06, 0.05], opacity: 0.8 }), M.curve(key, (t) => [x + t, y + f(t)], [0, 10], { n: 900, ...o }),
      M.fade(key + ' now', () => part(heard(), 0, 0.1), () => M.line(key + ' line', () => [x + heard(), y], () => [x + heard(), y + f(heard())]))];
  };
  const sound = () => [
    strip('chord', chord, 3.052, 0.748, 1, { color: BLUE, w: 2, opacity: 0.75 }), M.curve('chord so far', (t) => [-6.415 + t, 3.052 + chord(t)], [0, heard], { color: BLUE, n: () => 2 + 90 * heard() }),
    M.text('Pressure', 'Pressure', { at: [-6.87, 3.556], size: 0.397, align: 'left' }), M.text('Time', 'Time', { at: [2.45, 1.793], size: 0.397, align: 'left' }),
    NOTES.map((n) => { const [name, , , color, y, label] = n; return [strip(name, note(n), y, 0.37, 0.5, { color }), M.text(name + ' name', name, { at: [-1.415, y + label], size: 0.245, color })]; }),
  ];

  // Where else it is at home. Letter after letter lights up, and a flower of three beats is wound meanwhile.
  const lit = (i, far) => clamp((clamp(topics() - i) * 1.3 - far) / 0.3), f3 = signal([[0.5, 3]], 0.75), petal = (p) => [1.215 * p[0], -1.852 + 1.215 * p[1]], think = () => part(topics(), 1.08, 1.5);
  const subjects = () => [
    SUBJECTS.map((words, i) => [...words].map((c, k) => c === ' ' ? [] : M.text(`${i} ${k}`, c, { at: [-6.62 + width(words.slice(0, k), 0.505), 3.15 - 0.948 * i], size: 0.505, align: 'left', opacity: () => 0.19 + 0.81 * lit(i, k / words.length) }))),
    person('speaker', { at: () => mix([5.28, 0.504], [5.36, 0.444], think()), k: () => 0.917 - 0.06 * think(), height: () => mix(2.68, 2.78, think()), blink: () => 0.35 * think(), pose: () => ['flat droop', 'flat chin', think()], look: () => think() > 0.5 ? [-1, 0] : [-0.9, 0.7], mouth: () => think() > 0.5 ? 'smile' : 'flat' }),
    M.fade('flower', () => 0.45 + 0.55 * part(flower(), 0, 0.06), () => [
      M.plane('plane', [-2.37, 2.37, -1.335, 1.335], { at: [0, -1.852], unit: 1.215, color: BLUE, strength: 0.8, faint: 0.16 }), M.circle('circle', { at: [0, -1.852], r: 1.215, w: 2, dash: [0.08, 0.08] }),
      M.curve('wound', (t) => petal(wound(f3, t, flower())), [0, 2.935], { w: 2, n: 900 }), M.dot('centre', () => petal(f3.mean(flower(), 2.935)), { color: RED, r: 0.03 })]),
  ];

  return { scene: [
    on('film', () => [Array.from({ length: 29 }, (_, i) => ring(i)).flat(), M.text('credit', 'after a film by 3Blue1Brown', { at: [0, -2.667], size: 0.5, write: () => part(credit(), 0.12, 1) })]),
    on('machine', () => [M.fade('machine', () => 1 - here(), machine), M.fade('class', here, class_)]),
    on('sound', sound), on('subjects', subjects),
  ] };
});
