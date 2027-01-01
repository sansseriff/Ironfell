// The plane as the plane of complex numbers, e^(xi) turning in it, and the winding and its centre of mass as one formula.
import { GREEN, PINK, RED, T, TEAL, WHITE, YELLOW, clamp, ease, mix, part, pulse, stage } from 'stage';
import { centre, signal, spectrum, speed as rate_, timeGraph, winding as wind, wound } from 'machine';
import { bubble, creature } from 'creatures';
import { END, ROUND, WHOLE, ZERO, beats, complexPlane, exponential, integral, middle, on, panel, plate, rotation, windOn } from 'complex';

defineModel((inputs, ui) => {
  const { scene, back, winding, panel: above, speed, lit, drawn, hand, hands, title, numbers, point, value, wander, arrow, angle, walked, way, units, formula, pointed, rate, seconds, f, minus, scaled, groups, slide, asked, name, boxed, teacher, bend, plot, thin, sampled, carried, adding, sum, index, limit, student, mass } = inputs;
  const SEA = ['#209fce', '#136e8b', '#50bae0'];   // the three who listen
  const M = stage(ui), g = beats(), px = (x, y) => [(x - 960) / 135, (540 - y) / 135], only = (word, make) => ui.when(() => scene() === word, () => [make()].flat(Infinity));
  const near = (v, n) => clamp(1 - Math.abs(v - n));

  // The point that wanders: four petals about where it starts, two to the right and two to the left.
  const at = ui.derived(() => { const [a, b] = g.mean(winding()), q = 2 * Math.PI * ease(wander()), r = Math.sin(2 * q); return [a + r * Math.cos(q), b + r * Math.sin(q)]; });
  const called = () => { const [a, b] = at().map((v) => (Math.abs(v) < 0.005 ? 0 : v).toFixed(2).replace('-', '−')); return `${a}${b[0] === '−' ? '' : '+'}${b}𝑖`; };
  const coordinates = () => M.fade('point', point, () => [
    M.line('real part', () => on([0, at()[1]]), () => on(at()), { color: PINK, w: 3.5 }), M.line('imaginary part', () => on([at()[0], 0]), () => on(at()), { color: PINK, w: 3.5 }), M.dot('point dot', () => on(at()), { color: RED }),
  ]);

  // The number that stands with i in the exponent. A turn each second at first, and from then on a turn in ten.
  const x = () => seconds() > 0 ? rate() === 'tenth' ? 0.2 * Math.PI * (seconds() - 13) : 2 * Math.PI * seconds() : angle();
  const sayings = [['Time', YELLOW, 1.576, 2.2], ['Frequency', RED, 1.05, 2.31], [T`f=1/10`, RED, 1.195, 2.31]];
  const first = () => mix(px(1105, 660), px(1128, 371), ease(formula()));
  const E = () => mix(first(), mix([WHOLE[0] - 2.53, WHOLE[1] + 0.52], WHOLE, ease(sum())), Math.max(scaled(), sum()));

  // Samples: twenty, a hundred, five hundred. They rise out of the axis one after another, and copies of them go over to the plane.
  const COUNT = [20, 100, 515], times = COUNT.map((n) => Array.from({ length: n }, (_, i) => END * i / (n - 1)));
  const P = panel(M, 'signal', { g, name, marked: () => clamp(2 * (boxed() - 2.5)) * clamp(4 - boxed()), opacity: above, w: () => mix(4, 1.5, clamp(thin())) });
  const dots = (key, opacity, places, color = PINK) => M.fade(key, opacity, () => ui.points({ key: key + ' all', diameter: 10.5, color, xy: () => Float32Array.from(places().flatMap(([a, b]) => [M.X(a), M.Y(b)])) }));
  // From a to b on a slight bend, 30 degrees of a circle.
  const over = (a, b, u) => { const q = Math.PI / 12, k = Math.sin(q * u) / Math.sin(q), t = q * (u - 1), c = Math.cos(t), s = Math.sin(t), [x, y] = [b[0] - a[0], b[1] - a[1]]; return [a[0] + k * (x * c - y * s), a[1] + k * (x * s + y * c)]; };
  const samples = COUNT.map((_, k) => ({
    here: dots(`samples ${k}`, () => clamp(sampled() - k) * clamp(3 * (k + 1.35 - sampled())), () => times[k].map((t) => P.P(t, g.at(t) * ease(part(sampled() - k, 0.5 * t / END, 0.5 * t / END + 0.5))))),
    there: dots(`samples over ${k}`, () => carried() > k ? clamp(4 * (k + 2 - carried())) : 0, () => { const u = Math.min(1, carried() - k); return times[k].map((t) => over(P.P(t, g.at(t)), on(wound(g, t, 0.2)), u)); }),
  }));
  const added = ui.when(() => adding() > 0 && adding() < 1, () => times[0].map((t, i) => M.dot(`added ${i}`, () => on(wound(g, t, 0.2)), { color: TEAL, r: 0.05, opacity: () => pulse((adding() * 1.5 - i / 19) * 2) })));

  // The student's right arm: hanging, at the head, at the chin. Each is a line through [x, y, how thick].
  const ARMS = [[[1700, 636, 42], [1752, 640, 40], [1788, 663, 30], [1815, 700, 22], [1842, 735, 14]], [[1700, 636, 42], [1752, 622, 40], [1746, 580, 26], [1698, 561, 18], [1661, 580, 8]], [[1700, 632, 44], [1758, 642, 44], [1750, 682, 42], [1694, 680, 30], [1645, 655, 12]]];
  const arm = () => { const s = student(), line = s < 1 ? mix(ARMS[0], ARMS[1], ease(s)) : mix(ARMS[1], ARMS[2], ease(s - 1)), bend = (i, t) => { const [a, b, c, d] = [-1, 0, 1, 2].map((k) => line[clamp(i + k, 0, 4)]); return b.map((v, n) => v + t / 2 * (c[n] - a[n] + t * (2 * a[n] - 5 * v + 4 * c[n] - d[n] + t * (3 * (v - c[n]) + d[n] - a[n])))); };
    const at = Array.from({ length: 41 }, (_, i) => bend(Math.min(3, Math.floor(i / 10)), i < 40 ? i % 10 / 10 : 1)), side = (k) => at.map(([x, y, w], i) => { const [a, b] = [at[Math.max(0, i - 1)], at[Math.min(40, i + 1)]], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return px(x - k * w / 2 * (b[1] - a[1]) / l, y + k * w / 2 * (b[0] - a[0]) / l); }); return [...side(1), ...side(-1).reverse()]; };

  const box = (k, key, edges, color) => M.fade(`${key} box`, () => boxed() > 2 * k ? clamp(2 * k + 2 - boxed()) : 0, () => M.box(key + ' frame', edges, { color, to: () => clamp(boxed() - 2 * k) }));
  const plane = () => [
    complexPlane(M, 'plane', { labels: numbers }), coordinates(),
    M.fade('way', () => way() * (walked() > 0 ? 1 : 0), () => M.curve('way walked', (t) => on([Math.cos(t), Math.sin(t)]), [0, () => walked() * Math.min(angle(), 2 * Math.PI)], { color: RED, n: 120 })),
    M.fade('units', () => units(), () => plate(M, 'two units', () => `${angle().toFixed(2)} units`, { at: () => mix(px(700, 392), px(1029, 462), ease(units())), align: 'left', color: RED })),
    M.fade('wound', lit, () => windOn(M, 'flower', { g, f: winding, until: () => Math.max(0.001, Math.min(hand(), END * drawn())), w: () => mix(4, 1.7, clamp(thin() - 1)) })),
    M.fade('value', value, () => plate(M, 'number', called, { at: () => { const [a, b] = on(at()); return [a + 0.163, b - 0.5]; }, align: 'left' })),
    M.fade('arrow', () => arrow() > 0 ? clamp(4 * arrow()) : 0, () => exponential(M, 'turning', { x, long: arrow })),
    M.fade('title', title, () => plate(M, 'complex plane', 'Complex plane', { at: [0, 3.15], write: title })),
    P.items,
    M.fade('hands', hands, () => [M.arrow('length', ZERO, () => on(wound(g, hand(), winding())), { color: GREEN, w: 6.5 }), M.arrow('height', () => P.P(hand(), 0), () => P.P(hand(), g.at(hand())), { w: 6, tip: 0.16 })]),
    samples.map((s) => s.here), ui.when(() => carried() < 3 && carried() % 1 > 0, () => M.curve('graph over', (t) => over(P.P(t, g.at(t)), on(wound(g, t, 0.2)), carried() % 1), [0, END], { w: 1.7, n: 700, opacity: 0.8 })), samples.map((s) => s.there), added,
    M.fade('speed', speed, () => rate_(M, 'cycles', winding, { at: [-6.652, 0.355] })),
    M.fade('formula', () => clamp(3 * formula()), () => rotation(M, 'rotation', { at: E, f, minus, g: () => clamp(3 * scaled() - 2) + clamp(sum()), k: () => index() * (1 - clamp(3 * limit())) })),
    ui.when(() => scaled() > 0 && scaled() < 1, () => M.text('coming', T`g(t)`, { at: () => mix([-2.57, 3.5], [1.245, 1.38], ease(scaled())), align: 'left', color: YELLOW })),
    sayings.map(([words, color, left, y], i) => M.fade(`saying ${i}`, () => near(pointed(), i + 1), () => [plate(M, `words ${i}`, words, { at: [left, y], align: 'left', color, write: () => i ? 1 : clamp(pointed()) }), M.arrow(`to ${i}`, [i ? 2.17 : 2.14, i ? 2.11 : 2.08], [i ? 2.17 : 2.14, i ? 1.8 : 1.77], { color, tip: 0.11 })])),
    M.fade('sum', () => sum() * (1 - clamp(2 * limit())), () => [plate(M, 'one of N', T`\frac{1}{N}`, { at: [2.45, 0.84], write: sum }), plate(M, 'all of them', T`\sum_{k=1}^{N}`, { at: [3.19, 0.84], write: sum })]),
    M.fade('integral', () => clamp(2 * limit() - 0.6), () => integral(M, 'all')),
    box(0, 'formula', [1.15, 1.15, 3.69, 1.88], YELLOW), box(1, 'interval', [1.08, 0.363, 2.625, 0.96], YELLOW), box(2, 'whole', ROUND, RED),
    M.fade('mass', () => clamp(3 * mass()), () => [middle(M, 'centre', { g, f: winding }), M.arrow('to the centre', px(1094, 411), px(822, 675), { color: RED, w: 6, to: mass })]),
    M.fade('teacher', () => teacher() > 3 ? 4 - teacher() : clamp(teacher()), () => [creature(M, 'teacher pi', { at: [5.4, -2.07], height: 2.645, look: [-0.9, 0.6], pose: () => teacher() < 2 ? ['flat droop', 'raise droop', teacher() - 1] : ['raise droop', 'raise raise', clamp(teacher() - 2)], mouth: 'flat' }),
      M.fade('delight', () => clamp(4 * teacher() - 10), () => M.shape('open mouth', [[1599, 486], [1642, 486], [1640, 493], [1630, 498], [1612, 498], [1602, 494]].map((q) => px(...q)), { fill: '#000000' }))]),
    M.fade('student', () => clamp(1.5 * student()), () => [creature(M, 'student pi', { at: () => mix([5.33, -3.09], [5.37, -3.3], clamp(student() - 1)), height: () => mix(2.53, 2.785, clamp(student() - 1)), color: SEA[1], look: [-0.9, 0.4], blink: () => 0.35 * clamp(student() - 1), pose: 'flat flat', mouth: () => student() < 1.5 ? 'sad' : 'flat' }), M.shape('student arm', arm, { fill: SEA[1] })]),
  ];

  // What came before: the plot of a signal of two beats, itself wound up.
  const pure = signal([[2, 2]], 0), peak = { at: (t) => pure.mean(t, 5)[0] };
  const before = () => {
    const A = M.axes('plot', { at: px(94, 229), x: { to: 5, unit: 2.5, small: 0.25, labels: [1, 2, 3, 4], past: 0.25, gap: 0.385 }, y: { from: -1.25, to: 1.25, unit: 0.8, step: 1, past: 0.45 } }), o = px(371, 739);
    const S = spectrum(M, 'again', { g: { mean: (t) => [0.25 * Math.cos(4 * Math.PI * t)] }, f: back, at: px(873, 810), box: [...px(709, 990), ...px(1886, 597)], low: -0.5, high: 0.5, labels: [-0.5, 0, 0.5], title: '', color: PINK });
    return [A.items, A.graph('peak', peak.at, [0, 5], { color: RED, n: 700 }), M.plane('small plane', [-1.5, 1.5, -1.35, 1.2], { at: o, unit: 1.5, strength: 0.8, faint: 0.16 }), M.circle('small circle', { at: o, r: 1.5, w: 2, dash: [0.1, 0.1] }),
      M.curve('plot wound', (t) => { const [a, b] = wound(peak, t, back()); return [o[0] + 1.5 * a, o[1] + 1.5 * b]; }, [0, 5], { color: RED, n: 1600 }), M.dot('centre of the plot', () => [o[0] + 0.02, o[1] + 0.02], { color: PINK }),
      rate_(M, 'back', back, { at: px(98, 487) }), plate(M, 'centre of mass', 'Center of mass', { at: px(371, 1010), color: RED }), S.items, plate(M, 'title', T`x\text{-coordinate for center of mass}`, { at: px(947, 664), align: 'left', size: 0.415, color: RED })];
  };

  // The machine of the chapters before, with three beats a second.
  const three = signal([[0.9, 3]], 1), low = [-4.511, -1.4];
  const machine = () => {
    const A = timeGraph(M, 'three beats', { g: three }), bent = (t) => { const a = A.P(t, three.at(t)), [p, q] = wound(three, t, winding()), b = [low[0] + p, low[1] + q], u = -Math.PI * ease(bend()), c = mix(a, b, 0.5), d = [a[0] - c[0], a[1] - c[1]]; return [c[0] + d[0] * Math.cos(u) - d[1] * Math.sin(u), c[1] + d[0] * Math.sin(u) + d[1] * Math.cos(u)]; };
    return [A.items, M.text('beats', '3 beats/second', { at: [-1.93, 3.31], size: 0.415 }), wind(M, 'winding', { g: three, f: winding, curve: () => bend() >= 1 ? 1 : 0 }), ui.when(() => bend() < 1, () => M.curve('bent', bent, [0, END], { n: 900 })),
      ui.when(plot, () => [spectrum(M, 'centres', { g: three, f: winding, title: T`x\text{-coordinate for center of mass}` }).items, centre(M, 'centre of three', { g: three, f: winding }), rate_(M, 'cycles of three', winding, { at: [-6.53, 0.53] }), plate(M, 'name of the centre', 'Center of mass', { at: [-4.51, -3.49], color: RED })])];
  };

  // Two planes: one slides up as far as the other turns.
  const u = 99 / 135, L = { x0: -5.215, x1: 0, y0: -3.126, y1: 2.755 }, R = { ...L, x0: 0, x1: 5.222 }, left = px(608, 565), right = px(1312, 565);
  const cut = (B, [a, b], [c, d]) => { let s = 0, e = 1; for (const [p, q] of [[a - c, a - B.x0], [c - a, B.x1 - a], [b - d, b - B.y0], [d - b, B.y1 - b]]) { if (Math.abs(p) < 1e-9) { if (q < 0) return []; } else if (p < 0) s = Math.max(s, q / p); else e = Math.min(e, q / p); } return s < e ? [mix([a, b], [c, d], s), mix([a, b], [c, d], e), [NaN, NaN]] : []; };
  const lines = (key, B, o, step, { turn = () => 0, up = () => 0, ...style }, pick = (i) => i) => M.poly(key, () => { const c = Math.cos(turn()), s = Math.sin(turn()), to = (a, b) => [o[0] + u * (a * c - b * s), o[1] + u * (a * s + b * c + up())]; return Array.from({ length: 2 * 9 / step + 1 }, (_, i) => i * step - 9).filter((i) => pick(i)).flatMap((i) => [...cut(B, to(i, -14), to(i, 14)), ...cut(B, to(-14, i), to(14, i))]); }, style);
  const grids = (key, B, o, move) => [lines(key + ' still half', B, o, 0.5, { color: '#14262b', w: 2 }, (i) => i % 1), lines(key + ' still', B, o, 1, { color: '#154654', w: 3 }), lines(key + ' half', B, o, 0.5, { color: '#173037', w: 2, ...move }, (i) => i % 1), lines(key + ' whole', B, o, 1, { color: '#2a93b5', w: 3, ...move }), M.line(key + ' rest', [B.x0, o[1]], [B.x1, o[1]], { color: '#777777', w: 3 })];
  const figure = (key, o) => [...[-3, -2, -1, 0, 1, 2, 3].map((n) => plate(M, `${key} ${n}`, String(n).replace('-', '−'), { at: [o[0] + n * u - 0.07, o[1] - 0.24], size: 0.22, align: 'right' })), ...[-3, -2, -1, 1, 2, 3].map((n) => plate(M, `${key} ${n}i`, `${n}𝑖`.replace('-', '−'), { at: [o[0] - 0.07, o[1] + n * u - 0.24], size: 0.22, align: 'right' }))];
  // Braces with thin ends and a point, along whatever `place` says: [how far along, how far out].
  const braced = (key, place) => { const row = (side) => Array.from({ length: 121 }, (_, i) => { const q = i / 120, tip = Math.abs(q - 0.5), end = Math.min(q, 1 - q), out = Math.exp(-((tip / 0.022) ** 1.3)) - Math.exp(-end / 0.02); return place(q, 0.1 * out, side * (0.008 + 0.022 * Math.min(1, Math.min(end, tip) / 0.06))); }); return M.shape(key, [...row(1), ...row(-1).reverse()]); };
  const euler = () => [
    plate(M, 'euler', 'Euler’s formula with introductory group theory', { at: px(960, 114), size: 0.507 }),
    M.box('film frame', [...px(239, 971), ...px(1679, 162)], { color: WHITE, to: groups }),
    M.fade('film', groups, () => [
      grids('sum', L, left, { up: slide }), grids('product', R, right, { turn: slide }), M.line('real up', () => [L.x0, left[1] + u * slide()], () => [0, left[1] + u * slide()], { w: 3 }), M.line('yellow line', [left[0], L.y0], [left[0], L.y1], { color: YELLOW, w: 3 }),
      ['real', 'imaginary'].map((n, i) => M.poly('turned ' + n, () => { const a = slide() + i * Math.PI / 2, d = [9 * Math.cos(a), 9 * Math.sin(a)]; return cut(R, [right[0] - d[0], right[1] - d[1]], [right[0] + d[0], right[1] + d[1]]).slice(0, 2); }, { w: 3 })), M.line('between', [0.01, L.y0], [0.01, L.y1], { color: '#e8e838', w: 7 }),
      figure('left', left), figure('right', right), M.circle('unit circle', { at: right, r: u, color: YELLOW, w: 3.5 }), M.curve('half of it', (t) => [right[0] + u * Math.cos(t), right[1] + u * Math.sin(t)], [0, Math.PI], { color: GREEN, w: 4.5, n: 60 }),
      M.dot('number', () => [left[0], left[1] + u * slide()], { color: GREEN, r: 0.06 }), M.dot('middle', right, { color: GREEN, r: 0.06 }), M.dot('power', () => [right[0] + u * Math.cos(slide()), right[1] + u * Math.sin(slide())], { color: YELLOW, r: 0.06 }),
      braced('up by pi', (q, out, w) => px(634 + 135 * (1.15 * out + w), mix(565, 253, q))), braced('half round', (q, out, w) => { const a = Math.PI * (1.06 * q - 0.03), d = 0.87 + out + w; return [right[0] + d * Math.cos(a), right[1] + d * Math.sin(a)]; }),
      plate(M, 'additive', T`\class{a}{\text{Additive}}\text{ group}`, { at: px(608, 228), size: 0.35, colors: { a: '#a9bd90' } }), plate(M, 'multiplicative', T`\class{m}{\text{Multiplicative}}\text{ group}`, { at: px(1312, 228), size: 0.35, colors: { m: YELLOW } }),
      plate(M, 'e to the x', T`e^x`, { at: px(886, 330), align: 'left', size: 0.45 }), M.arrow('to the other', px(886, 367), px(1039, 367), { w: 5, tip: 0.21 }), plate(M, 'pi units', T`\pi\text{ units}`, { at: px(658, 430), align: 'left', size: 0.43 }), plate(M, 'pi', T`3.14159\ldots`, { at: px(1312, 415), size: 0.43 }),
      plate(M, 'identity', T`e^{\class{p}{\pi i}}=\class{o}{-1}`, { at: px(797, 540), align: 'left', size: 0.65, colors: { p: GREEN, o: YELLOW } }),
    ]),
  ];

  const question = () => [
    [[-5.6, SEA[0], 'flat droop', [0.9, 0.3]], [-2.85, SEA[1], null, [0.9, 0.3]], [-0.09, SEA[2], 'flat droop', [-0.5, 1]]].map(([a, color, pose, look], i) => creature(M, `listener ${i}`, { at: [a, -3.5], height: 2.14, color, flip: true, pose: pose ?? (() => ['flat droop', 'flat raise', clamp(2 * asked())]), look })),
    creature(M, 'speaker', { at: [5.33, -3.5], height: 2.667, look: [-1, 0], mouth: () => asked() > 1 ? 'smile' : 'flat' }),
    bubble(M, 'why', { box: [...px(702, 555), ...px(1401, 208)], to: px(753, 690), lines: ['Why are you', 'telling us this?'], write: () => clamp(asked()), gap: 0.3, lead: 1.19 }),
  ];
  return { scene: [only('before', before), only('plane', plane), only('groups', euler), only('question', question), only('machine', machine)] };
});
