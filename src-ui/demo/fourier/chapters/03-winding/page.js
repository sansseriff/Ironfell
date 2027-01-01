// The machine that winds a signal round a circle, from the first beat to the plot of its centre of mass.
import { BLUE, GREY, PINK, RED, TEAL, T, WHITE, YELLOW, clamp, ease, mix, part, pulse, stage } from 'stage';
import { centre, signal, spectrum, speed, timeGraph, turns, winding as wind, wound as woundAt } from 'machine';
import { creature } from 'creatures';

defineModel((inputs, ui) => {
  const { drawn, label, braces, edges, portion, bound, plane, bend, wound, winding, speed: said, turns: marks, hand, ray, arrow, line, rest, beats, boxed, creature: here, wire, center, pointer, named, corner, plot, wander, title, swept, looking, glow, compact, lift, light, almost } = inputs;
  const M = stage(ui), END = 4.4, g = signal([[0.9, 3]], lift), full = signal([[0.9, 3]]);
  // What is looked at is bright, and the rest is dim.
  const bright = (what) => () => looking() === 'all' || looking() === what ? 1 : 0.25, shine = (what, c) => () => looking() === what ? ui.mix(c, PINK, pulse(glow())) : c;
  const small = () => compact() ? 0.8 : 1, at = () => compact() ? [-4.615, -1.496] : [-4.511, -1.4];

  // The signal. As it is pulled down to waver about zero its curve goes down with it, and the axis up.
  const A = timeGraph(M, 'signal', { g, at: () => [-6.415, 1.489 + 0.4 * (1 - lift())], nameAt: () => [9.785 + 0.3 * (1 - lift()), -0.513], until: drawn, color: shine('signal', YELLOW) });
  const near = (t) => (t % END) || (t > 0 ? END : 0), turning = (x) => () => { const t = x() % END; return t > 0.001 && t < END - 0.001 ? 1 : 0; };
  const signalLabel = M.text('beats', '3 beats/second', { at: () => [-1.93, mix(0.84, 3.325, clamp(label() - 1))], size: 0.415, align: 'center', opacity: () => clamp(label()) });
  const toTop = (key, x, color, on) => M.dashed(key, () => A.P(x(), 0), () => A.P(x(), 1.9 + 0.35 * (key === 'bound' ? 0 : 1)), { color, w: 3.5, opacity: on });

  // The wound signal: what is ahead of the hand can be dim.
  const P = (t, f) => { const [a, b] = woundAt(g, t, f), [x, y] = at(), u = small(); return [x + u * a, y + u * b]; };
  const tip = () => P(near(hand()), winding());
  // Each point of the graph goes half way round to its place on the circle, clockwise.
  const bent = (t) => { const a = A.P(t, full.at(t)), b = P(t, 0.17), u = -Math.PI * bend(), c = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], d = [a[0] - c[0], a[1] - c[1]]; return [c[0] + d[0] * Math.cos(u) - d[1] * Math.sin(u), c[1] + d[0] * Math.sin(u) + d[1] * Math.cos(u)]; };
  const S = spectrum(M, 'plot', { g, f: swept, opacity: 1, title: '', frame: () => 1 });
  const from = M.ui.derived(() => compact() ? (corner() ? [-6.63, 0.355] : [-2.4, 0.26]) : mix([-2.27, 0.38], [-6.53, 0.53], corner()));
  const massAt = () => { const [x, y] = at(), u = small(), m = g.mean(winding()), q = wander() % 1, s = Math.sin(Math.PI * q); return [x + u * (m[0] + s * 0.55 * Math.sin(9.5 * q)), y + u * (m[1] + s * 0.62 * Math.sin(14 * q + 0.9))]; };

  return { scene: [
    ui.when(() => portion() > 0 && portion() < 2, () => M.shape('portion', () => { const u = clamp(portion()), a = A.P(2.2 - 2.2 * u, 0), b = A.P(2.2 + 2.2 * u, 2); return [a, [b[0], a[1]], b, [a[0], b[1]]]; }, { fill: '#2c6b5c', opacity: () => clamp(2 - portion()) })),
    ui.when(() => light() > 0 && light() < 1, () => M.circle('light', { at: () => mix([-4, 0], [3.55, -0.9], clamp(light() * 2)), r: () => mix(6, 0.1, clamp(light() * 1.2)), fill: '#333333', color: 'none', opacity: 0.3 })),
    M.fade('the signal', bright('signal'), () => [
      ...A.items, signalLabel,
      M.fade('turns', marks, () => turns(M, 'turn', A, winding)),
    ]),
    // Three beats lie between the first second and the next.
    M.fade('edges', edges, () => [1, 2].map((t) => M.dashed(`edge ${t}`, () => A.P(t, 0), () => A.P(t, 2.15), { color: RED, w: 3, to: edges }))),
    ...[0, 1, 2].map((i) => M.fade(`brace ${i}`, () => clamp(braces() - i), () => M.brace(`brace of ${i}`, () => A.P(1 + i / 3, 2.05), () => A.P(1 + (i + 1) / 3, 2.05), { depth: 0.16 }))),
    M.fade('marching', () => beats() > 13 ? 14 - beats() : 1, () => Array.from({ length: 13 }, (_, i) => M.fade(`beat ${i}`, () => clamp((beats() - i) / 3), () => M.brace(`brace at ${i}`, () => A.P(i / 3, 2.05), () => A.P((i + 1) / 3, 2.05), { depth: 0.16 })))),
    ui.when(() => bound() !== 'none', () => toTop('bound', () => bound() === 'first' ? 0 : END, RED, 1)),

    M.fade('the plane', () => bright('winding')() * plane(), () => [
      wind(M, 'plane', { g, f: winding, at, unit: small, span: () => compact() ? 2.5 : 2.1, circle: 1, grid: 1, curve: () => wound() * rest(), color: shine('winding', YELLOW) }),
      ui.when(() => hand() > 0 && wound() > 0 && rest() < 1, () => M.curve('so far', (t) => P(t, winding()), [0, () => near(hand())], { n: () => 2 + 500 * near(hand()) })),
      ui.when(() => arrow() && turning(hand)() > 0, () => [M.arrow('hand', at, tip, { w: 6, tip: 0.22 })]),
      ui.when(() => line() && turning(ray)() > 0, () => M.dashed('ray', at, () => { const a = -2 * Math.PI * winding() * ray(), [x, y] = at(); return [x + 2.1 * Math.cos(a), y + 2.1 * Math.sin(a)]; }, { color: RED, w: 3.5 })),
      M.fade('the centre', center, () => [M.dot('centre', massAt, { color: RED, r: 0.085 }), M.fade('pointer', pointer, () => M.arrow('to the centre', [-2.35, -0.55], massAt, { color: RED, w: 4, tip: 0.22, to: pointer }))]),
      M.fade('speed', said, () => [...speed(M, 'speed', winding, { at: from })]),
      M.fade('name', center, () => M.text('centre of mass', 'Center of mass', { at: () => mix([-2.27, -0.42], [compact() ? -6.22 : -6.12, -3.49], corner()), size: 0.5, align: 'left', color: RED, write: named })),
    ]),
    ui.when(() => arrow() && turning(hand)() > 0, () => M.arrow('on the signal', () => A.P(hand() % END, 0), () => A.P(hand() % END, g.at(hand() % END)), { w: 6, tip: 0.22 })),
    ui.when(() => line() && turning(ray)() > 0, () => toTop('ray above', () => ray() % END, RED, 1)),
    ui.when(() => bend() > 0 && bend() < 1, () => M.curve('bent', bent, [0, END], { n: 900 })),

    ui.when(() => boxed() === 'signal', () => M.box('box', [-3.4, 3.12, -1.47, 3.75], { color: RED })),
    ui.when(() => boxed() === 'winding', () => M.box('box', [-2.4, 0.2, 1.97, 0.9], { color: RED })),

    M.fade('creature', here, () => [creature(M, 'pi', { at: () => wire() < 1 ? [5.5, -3.68] : [5.3, -3.68], height: 2.74, pose: () => ['raise droop', 'flat chin', part(wire(), 0.5, 1)], look: [-1, -0.15], mouth: () => wire() < 1 ? 'smile' : 'flat' }),
      ui.when(() => wire() > 0 && wire() < 1, () => M.curve('wire', (t) => { const u = wire(), [a, b] = woundAt(full, t, 1.03), c = mix([3.33, 0.1], [-4.511, -1.4], ease(part(u, 0.8, 1))), k = mix(0.42, 1, part(u, 0.8, 1)); return [c[0] + k * a, c[1] + k * b]; }, [0, END], { n: 1200 }))]),

    M.fade('the plot', () => bright('plot')() * plot(), () => [S.items,
      M.text('title', T`x\text{-coordinate for center of mass}`, { at: () => mix([-0.11, 0.21], [0.62, -0.24], almost()), size: () => mix(0.415, 0.39, almost()), align: 'left', color: RED, write: title }),
      M.text('almost', '“Almost Fourier Transform”', { at: [-0.08, 0.22], size: 0.47, align: 'left', write: () => part(almost(), 0.25, 0.9) })]),
  ] };
});
