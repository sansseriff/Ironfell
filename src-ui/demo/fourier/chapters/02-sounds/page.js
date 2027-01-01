// The same pressure functions draw the notes, the measuring sticks and their sum.
import { BLUE, GREEN, GREY, PINK, RED, TEAL, WHITE, YELLOW, clamp, ease, mix, part, pulse, stage, val } from 'stage';

const tau = Math.PI * 2, cos = (n, t) => Math.cos(tau * n * t);
const edge = 1 / (1 + Math.exp(5));
const smooth = (x) => x <= 0 ? 0 : x >= 1 ? 1 : (1 / (1 + Math.exp(5 - 10 * x)) - edge) / (1 - 2 * edge);
const notes = [['D294', PINK, 14], ['A440', YELLOW, 21], ['F349', TEAL, 16.8], ['C523', RED, 25.2]];
const wave = (i, t) => 0.35 * smooth(Math.min(t, 1 - t) / 0.3) * cos(notes[i][2], t);
const chord = (t, four) => (wave(0, t) + wave(1, t) + (four ? wave(2, t) + wave(3, t) : 0)) / (four ? 2 : 1);

defineModel((inputs, ui) => {
  const { echo, axes, count, pitch, drawn, stack, guide, measure, add, combine, scan, whole, where, highlight, compact, extra, recording, sample, lift, divider, parts, aside, think, boxed, scene, stir } = inputs;
  const M = stage(ui), X = (t) => -6.41 + 10 * t, top = () => 2.25 + 0.8 * smooth(count() - 1);
  const scale = () => 1 - smooth(compact()) / 2, row = (i) => mix(top() - smooth(stack()) * 2.6 * (i + 1), [0.93, -0.37, -1.62, -2.92][i], smooth(compact()));
  const traced = () => clamp(drawn() - Math.floor(pitch()));
  // The listener curls one arm under his chin and points with the other.
  const listener = (key, chin, point, look, down, blink, smile) => {
    const L = M.inner({ x: -5.25, y: () => -3.51 - down(), s: 1 / 135 }), blue = '#146b87';
    const outline = (name, path) => ui.path({ key: key + name, fill: blue, stroke: 'none', d: () => {
      const [a, ...curves] = path(), p = (pts) => pts.map((v, i) => (i % 2 ? L.Y(v) : L.X(v)).toFixed(2)).join(' ');
      return 'M' + p(a) + curves.map((q) => 'C' + p(q)).join('') + 'Z';
    } });
    const eye = (x) => {
      const y = () => 380 - 12 * blink(), pupil = () => [x + 12, y() + 10 * look()];
      return [L.shape(key + ' eye' + x, () => Array.from({ length: 40 }, (_, j) => [x + 28 * cos(1, j / 40), y() + (1 - blink()) * 24 * Math.sin(tau * j / 40)])),
        L.dot(key + ' pupil' + x, pupil, { color: '#000000', r: () => 12 * (1 - blink()) }),
        L.dot(key + ' glint' + x, () => [x + 8, pupil()[1] + 6], { r: () => 4 * (1 - blink()) })];
    };
    return [eye(11), eye(92),
      outline('left leg', () => [[-10, 337], [-39, 228, -87, 112, -124, 40], [-149, -2, -91, -17, -78, 17], [-56, 84, -16, 228, 9, 337]]),
      outline('right leg', () => [[105, 337], [80, 247, 34, 26, 88, 0], [110, -9, 144, 13, 126, 44], [84, 137, 99, 254, 123, 337]]),
      outline('arm', () => mix([[-52, 366], [-104, 364, -146, 316, -181, 256], [-189, 241, -172, 237, -164, 247], [-130, 301, -97, 322, -52, 322]],
        [[-52, 369], [-110, 371, -151, 213, 32, 296], [37, 301, 40, 305, 42, 310], [-20, 289, -66, 305, -62, 326]], chin())),
      outline('bar', () => { const u = chin(), v = point(), x = 221 - 47 * u; return [[-64, 366 + 3 * u], [-18, 367 + 3 * u, x - 19, 367 + 3 * u, x, 366 + 3 * u], [x + 31, 366 + 30 * v, x + 29, 322 - 15 * u + 14 * v, x, 322], [x - 30, 322, -23, 320 + 5 * u, -64, 322 + 3 * u]]; }),
      L.curve(key + ' mouth', (t) => [48 - 26 * chin() + (13 + 11 * smile()) * t, 339 + 9 * smile() * t * t], [-1, 1], { color: '#000000', w: 4 * 135, n: 15 }),
    ];
  };

  // Successive fronts spread from the cone. The lower note sends them farther apart.
  const speaker = () => {
    const S = M.inner({ y: () => -4 * smooth(stack()) }), cone = [0, -2.72];
    const fronts = (key, travel, spacing, n) => Array.from({ length: n }, (_, i) => {
      const radius = () => smooth(0.5 + (travel() - i * spacing) * (2 / 7));
      return ui.when(() => radius() > 0.002 && radius() < 0.89, () => S.circle(key + i, { at: cone, r: () => 5 * radius(), w: () => 5 * (1 - radius()), opacity: () => clamp(1.07 - 0.95 * radius()) }));
    });
    const motion = () => mix(-1.755, 2.695, echo()), reach = () => traced() * (pitch() === 0 ? 7 : 4);
    const pointing = () => clamp(count()) * (1 - ease((drawn() - 1) * 4));
    return [
      listener('listening', () => (1 - clamp(count())) * ease(echo() * 4) + clamp(pitch() - 1), pointing,
        () => echo() < 0.1 || count() > 0 && pitch() !== 1 || axes() > 0 && axes() < 0.75 ? 1 : -0.6, () => 4 * smooth(stack()),
        () => pulse(part(axes(), 0.02, 0.2)), () => ease(traced() * 4) * (1 - Math.abs(pitch() - 1))),
      S.box('cabinet', [-0.605, -3.33, 0.605, -1.515], { color: WHITE, w: 5 }),
      ...[-0.45, 0.45].map((x) => [S.line('leg' + x, [x, -3.33], [x, -3.48], { w: 5 }), S.line('foot' + x, [x - 0.08, -3.48], [x + 0.08, -3.48], { w: 5 })]),
      S.circle('tweeter', { at: [0, -1.815], r: 0.15, w: 5 }), S.circle('woofer', { at: cone, r: 0.45, w: 5 }),
      S.circle('cap', { at: cone, r: 0.075, w: 5 }), S.circle('glint', { at: cone, r: 0.3, w: 5, to: 0.25 }),
      ui.when(() => echo() < 1, () => fronts('first', motion, 1 / 6, 10)),
      ui.when(() => pitch() === 0 && traced() < 1, () => fronts('again', () => (reach() - 3.05) * 0.568, 1 / 6, 10)),
      ui.when(() => pitch() >= 1 && traced() < 1, () => fronts('low', () => reach() - 1.738, 0.3, 6)),
      ui.when(() => pitch() === 2 && traced() < 1, () => fronts('high', () => reach() - 1.738, 1 / 6, 10)),
    ];
  };

  // The dashed line is the pressure at rest, above the time axis.
  const graph = (key, y, s, ink) => {
    const at = (x, v) => () => [X(x), y() + (v - 0.75) * s()], line = (name, a, b, to) => ui.when(() => to() > 0, () => M.line(key + name, a, b, { color: GREY, to }));
    return [
      line('vertical', at(0, -1), at(0, 1), () => part(val(ink), 0, 0.32)),
      line('horizontal', at(-0.02, 0), at(1, 0), () => part(val(ink), 0.32, 0.64)),
      ...[-1, -0.5, 0, 0.5, 1].map((v, i) => line('tick' + i, at(-0.01, v), at(0.01, v), () => part(val(ink), i * 0.05, 0.15 + i * 0.05))),
      ...Array.from({ length: 10 }, (_, i) => line('mark' + i, at((i + 1) / 10, -0.05), at((i + 1) / 10, 0.05), () => part(val(ink), 0.5 + i / 30, 0.6 + i / 30))),
      ui.when(() => val(ink) > 0.95, () => M.dashed(key + 'rest', at(0, 0.75), at(1, 0.75), { color: GREY, w: 2, to: () => part(val(ink), 0.95, 1) })),
    ];
  };
  const note = (i) => {
    const [name, color] = notes[i], y = () => row(i), original = i < 2;
    const faint = () => 1 - 0.84 * smooth(count() - 1);
    const shown = () => {
      if (!original) return clamp(extra() * 2);
      if (pitch() >= 2) return 1;
      return i === 0 ? (pitch() >= 1 ? 1 : 0) : faint();
    };
    const until = () => !original ? smooth(part(extra(), 0.4, 1)) : i === 1 && pitch() >= 1 && pitch() < 2 ? 1 : traced();
    const labelY = () => original ? mix([1.065, -1.535][i], [0.93, -0.37][i] + 0.3075, smooth(compact())) : y() + 0.615 * scale();
    const label = () => i === 0 ? clamp(pitch()) : i === 1 ? Math.max(smooth(stack()), (1 - clamp(pitch())) * ease(echo() * 5)) : extra();
    return [
      M.fade(name + ' grid', () => original ? clamp(5 * smooth(stack())) : clamp(extra() * 12), () => graph(name, y, scale, original ? 1 : () => clamp(7 * extra()))),
      M.fade(name + ' sound', () => until() > 0 ? shown() : 0, () => M.curve(name, (t) => [X(t), y() + wave(i, t) * scale()], [0, until], { color, n: 800 })),
      M.fade(name + ' caption', label, () => M.text(name + ' label', name, { color, at: () => mix([0, -1.24], [X(0.5), labelY()], smooth(stack())), size: () => 0.5 * scale() })),
    ];
  };

  const heights = () => {
    const t = 2 / 7, a = wave(1, t), x = X(t);
    return [
      M.fade('guide', guide, () => M.line('instant', [x, -4], [x, 4])),
      M.fade('heights', () => measure() * (1 - smooth(compact())), () => [0, 1].map((i) => {
        const p = (h, u) => () => [x + (i ? 0.25 : 0.1) * Math.sin(Math.PI * u()), mix(row(i), top() + (i ? 0 : a), u()) + h * wave(i, t) * measure()];
        return [M.line('height' + i, p(0, () => 0), p(1, () => 0)), M.line('copy' + i, p(0, add), p(1, add), { color: () => ui.mix(WHITE, notes[i][1], add()) })];
      })),
      M.fade('highlight', () => 0.35 * highlight(), () => M.line('band', () => [X(where()), -4], () => [X(where()), 4], { w: 34, color: YELLOW })),
    ];
  };
  const sum = (four) => {
    const key = four ? 'four' : 'two', color = four ? BLUE : ui.mix(GREEN, GREY, 0.24), u = () => smooth(combine() - (four ? 1 : 0)), end = () => clamp(scan() - (four ? 1 : 0));
    const bar = (i) => {
      const p = (h) => () => [X(end()), i < 0 ? top() + h * chord(end(), four) : row(i) + h * scale() * wave(i, end())];
      return M.line(key + ' sample' + i, p(0), p(1));
    };
    return [
      ui.when(() => u() > 0 && u() < 1, () => notes.slice(0, four ? 4 : 2).map(([, c], i) => M.curve(key + i, (t) => [X(t), mix(row(i) + scale() * wave(i, t), top() + chord(t, four), u())], [0, 1], { n: 800, color: () => ui.mix(c, color, u()), w: () => 4 - 2 * u() }))),
      M.fade(key + ' sum', () => u() >= 1 ? four ? 1 : 1 - extra() : 0, () => [
        ui.when(() => end() < 1, () => M.curve(key + ' faint', (t) => [X(t), top() + chord(t, four)], [end, 1], { color, w: () => 2 + 2 * whole(), n: 800 })),
        ui.when(() => end() > 0, () => M.curve(key + ' traced', (t) => [X(t), top() + chord(t, four)], [0, end], { color, n: 800 })),
        ui.when(() => whole() < 0.5 && end() > 0 && end() < 1, () => (four ? [-1, 0, 1, 2, 3] : [-1, 0, 1]).map(bar)),
      ]),
    ];
  };
  const sound = () => [
    ui.when(() => smooth(stack()) < 1, speaker),
    M.fade('plot', () => clamp(axes() * 4), () => [
      graph('pressure', top, () => 1, axes),
      M.text('Pressure', 'Pressure', { at: () => [-6.14, top() + 0.51], size: 0.4, write: () => clamp(axes() * 3) }),
      M.text('Time', 'Time', { at: () => [2.9, top() - 1.27], size: 0.4, write: () => part(axes(), 0.55, 0.85) }),
      M.fade('count', () => Math.min(count() * 3, 2 - count()), () => [M.brace('period', [X(10 / 21), 2.8], [X(11 / 21), 2.8], { depth: 0.27 }), M.text('rate', 'Imagine 440 per second', { at: [X(0.5), 3.26], size: 0.4, write: () => clamp(count()) })]),
    ]),
    notes.map((_, i) => note(i)), heights(), sum(false), sum(true),
  ];

  // A new recording. Each wave peels away from a copy of the same sum.
  const microphone = () => {
    const frequencies = [1, 3, 4, 5, 10], total = (t) => frequencies.reduce((v, f) => v + 0.1 * cos(f, 2.5 * t), 0);
    const cursor = () => clamp(sample());
    const x = (t) => -6.373 + 11.984 * t, level = () => 3 * smooth(lift()), s = () => 1 - 0.25 * smooth(aside());
    const P = (t, y) => [mix(-6.373, -2.39, smooth(aside())) + s() * 11.984 * t, level() + 0.5 * (1 - s()) + s() * y];
    const component = (f, i) => {
      const u = () => smooth(parts() - (4 - i)), c = ui.mix(BLUE, RED, i / 4);
      const flash = () => pulse((boxed() - 0.145 * i) * 2.9);
      return ui.when(() => u() > 0, () => M.curve('component' + i, (t) => P(t, mix(total(t), -1.48 - i + 0.25 * cos(f, 2.5 * t) + 0.21 * flash(), u())), [0, 1], { n: 800, color: () => ui.mix(YELLOW, c, u() * (1 - flash())) }));
    };
    return [
      M.fade('recording axes', () => 1 - smooth(lift()), () => [
        M.line('left', [x(0), -1.5], [x(0), 1.5], { color: GREY }), M.line('bottom', [x(-0.02), -1], [x(1), -1], { color: GREY }),
        ...Array.from({ length: 7 }, (_, i) => M.line('pressure tick' + i, [x(0) - 0.12, i / 2 - 1.5], [x(0) + 0.12, i / 2 - 1.5], { color: GREY })),
        ...Array.from({ length: 5 }, (_, i) => M.line('time tick' + i, [x((i + 1) / 5), -1.1], [x((i + 1) / 5), -0.9], { color: GREY })),
      ]),
      M.curve('recorded', (t) => P(t, total(t)), [0, 1], { n: 900 }),
      M.fade('sampling', () => 1 - smooth((sample() - 1) * 10), () => [M.line('cursor', () => [x(cursor()), -1], () => [x(cursor()), 3]), M.dot('reading', () => [x(cursor()), total(cursor())], { color: PINK })]),
      M.fade('divider', divider, () => M.dashed('divide', () => P(0, -0.725), () => P(1, -0.725), { to: divider, dash: () => [s() * 0.05, s() * 0.05] })),
      frequencies.map(component),
      M.fade('observer', () => smooth(aside()), () => listener('thinking', think, () => 0, () => 1, () => 0, () => 0, () => 0)),
      M.fade('frame', () => Math.min(boxed() * 10, 2 - boxed()), () => M.poly('components', [[-2.49, 2.31], [6.7, 2.31], [6.7, -1.27], [-2.49, -1.27], [-2.49, 2.31]], { to: () => smooth(1.8 * boxed()) })),
    ];
  };

  // Stir at constant tangential speed. The nearer the centre, the more turns in the same distance.
  const paint = () => {
    const muddy = '#b6b462', colors = [BLUE, RED, YELLOW, GREEN];
    const wedge = (c, i) => {
      const point = (r, a) => { const theta = tau * (a + stir() * 2 / r); return [r * Math.cos(theta), r * Math.sin(theta)]; };
      const spiral = (a) => Array.from({ length: 360 }, (_, k) => point(2 / (1 + k * (2 / Math.max(0.03, 0.25 * stir()) - 1) / 359), a));
      return M.shape('paint' + i, () => [...spiral(i / 4), ...spiral((i + 1) / 4).reverse(), ...Array.from({ length: 49 }, (_, k) => point(2, (i + 1 - k / 48) / 4))], { fill: c });
    };
    return [M.dot('mixed', [0, 0], { r: 2, color: muddy }), ...colors.map(wedge),
      M.dot('centre', [0, 0], { r: () => Math.max(0.03, 0.25 * stir()), color: muddy }),
      M.dot('blending', [0, 0], { r: 1.91, color: muddy, opacity: () => part(stir(), 0.56, 1.5) }),
      M.fade('rim', () => part(stir(), 0.65, 1.5), () => colors.map((color, i) => M.curve('rim' + i, (t) => {
        const a = tau * (t + stir() - 0.5); return [1.955 * Math.cos(a), 1.955 * Math.sin(a)];
      }, [i / 4, (i + 1) / 4], { color, w: 12, n: 50 })))];
  };
  return { scene: [ui.when(() => scene() === 'paint', paint, () => [
    M.fade('notes', () => 1 - recording(), sound), M.fade('microphone', recording, microphone),
  ])] };
});
