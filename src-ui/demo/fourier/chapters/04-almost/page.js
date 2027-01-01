// What the winding machine makes of other signals: of two beats a second, of two notes at once, and why their sum comes apart again.
import { BLUE, GREEN, GREY, PINK, RED, TEAL, T, WHITE, YELLOW, clamp, ease, mix, part, stage, val } from 'stage';
import { signal, spectrum, speed, timeGraph, turns, wound as woundAt } from 'machine';
import { creature } from 'creatures';

defineModel((inputs, ui) => {
  const { scene, named, talk, mood, question, answer, ponder, formula, next, beats, count, winding, wound, mass, whole, old, fresh, hand, played, recalled, blended, second, names, together, machine: set, transformed, spectra, signals, aside, marked, pulled, mixed } = inputs;
  const M = stage(ui), END = 4.4, HAND = { w: 6, tip: 0.22 }, TAU = 2 * Math.PI, wave = (f) => (t) => Math.cos(TAU * f * t), hue = (a, b, t) => () => ui.mix(a, b, clamp(t()));
  const live = (make) => { const g = ui.derived(make); return { at: (t) => g().at(t), mean: (f, until) => g().mean(f, until) }; };
  const one = live(() => signal([[0.9, beats()]])), both = signal([[0.5, 2], [0.5, 3]], 1.1);

  // The machine: a signal above, wound up below, and beside it the plot of its centre of mass. `old` is a winding that fades away while another takes its place.
  const machine = (k, { g, color, at, unit = 1, span = [2.1, 2.1], speedAt, title, labels, seen = () => 1, name = WHITE, straight = false }) => {
    const A = timeGraph(M, k, { g, color }), P = (t, f) => { const [a, b] = woundAt(g, t, f), [x, y] = at(); return [x + unit * a, y + unit * b]; }, there = () => wound() >= 1;
    const S = spectrum(M, k + ' plot', { g, f: () => mass() > 1 && there() ? whole() ? 5 : winding() : 0, title: '', dot: false }), massAt = (f) => { const [a, b] = g.mean(f), [x, y] = at(); return [x + unit * a, y + unit * b]; };
    // Each point of the graph goes to its place on the circle along a quarter of a turn, clockwise, or straight.
    const bent = (t) => { const a = A.P(t, g.at(t)), b = P(t, winding()); if (straight) return mix(a, b, wound()); const u = -Math.PI / 2 * wound(), m = mix(a, b, 0.5), c = [m[0] - (a[1] - m[1]), m[1] + (a[0] - m[0])], d = [a[0] - c[0], a[1] - c[1]]; return [c[0] + d[0] * Math.cos(u) - d[1] * Math.sin(u), c[1] + d[0] * Math.sin(u) + d[1] * Math.cos(u)]; };
    const coil = (key, f) => [M.curve(`${k} ${key}`, (t) => P(t, f()), [0, END], { color, n: () => 2 + 310 * (3 + f()) }), M.fade(`${k} ${key} mass`, mass, () => M.dot(`${k} ${key} centre`, () => massAt(f()), { color: RED }))];
    return [...A.items, labels(A),
      M.fade(k + ' plane', () => part(seen(), 0, 0.35), () => [M.plane(k + ' grid', [-span[0], span[0], -span[1], span[1]], { at, unit, strength: 0.8, faint: 0.16 }), M.circle(k + ' circle', { at, r: unit, w: 2, dash: [0.05, 0.05] })]),
      ui.when(there, () => [turns(M, k + ' turn', A, winding, { end: 4.51 }),
        M.fade(k + ' new', fresh, () => coil('coil', winding)), M.fade(k + ' before', () => 1 - fresh(), () => [coil('old coil', old), speed(M, k + ' old speed', old, { at: speedAt })]),
        M.fade(k + ' hand', () => hand() > 0 ? fresh() : 0, () => [M.arrow(k + ' arrow', at, () => P(hand(), winding()), HAND), M.arrow(k + ' height', () => A.P(hand(), 0), () => A.P(hand(), g.at(hand())), HAND)])]),
      M.fade(k + ' how fast', () => part(seen(), 0.35, 0.55) * part(wound(), 0.1, 0.25) * fresh(), () => speed(M, k + ' speed', winding, { at: speedAt })),
      M.fade(k + ' named', () => name === RED ? wound() : 2 - mass(), () => [M.text(k + ' mass', 'Center of mass', { at: () => [speedAt()[0] + 0.41, -3.49], align: 'left', color: name, write: () => part(mass(), 0, 0.9) }),
        ui.when(() => name === WHITE && mass() > 0.2, () => M.arrow(k + ' pointer', () => [at()[0], -3.04], () => { const [x, y] = massAt(old()); return [x, y - 0.1]; }, { color: RED, w: 6, to: () => part(mass(), 0.2, 0.5) }))]),
      M.fade(k + ' beside', () => part(seen(), 0.5, 0.8), () => S.items),
      M.fade(k + ' found', () => clamp(mass() - 1) * part(seen(), 0.8, 1), () => [title, M.fade(k + ' dot', () => there() && winding() > 0 ? 1 : 0, () => M.dot(k + ' plot dot', () => S.P(winding(), g.mean(winding())[0]), { r: 0.05 }))]),
      ui.when(() => wound() > 0 && wound() < 1, () => M.curve(k + ' bent', bent, [0, END], { color, n: 900 }))];
  };
  const counted = (k, what) => () => M.fade(k + ' count', count, () => M.text(k + ' beats', what, { at: () => [-1.93, mix(3.66, 3.325, clamp(count() - 1))], size: 0.415, write: count }));
  const halves = (A) => M.fade('halves', () => count() > 0 ? 2 - count() : 0, () => [[1, 2].map((t) => M.dashed(`edge ${t}`, () => A.P(t, 0), () => A.P(t, 1.9), { w: 3, to: count })),
    [1, 1.5].map((t, i) => M.brace(`brace ${t}`, () => A.P(t, 2), () => A.P(t + 0.5, 2), { depth: 0.16, opacity: () => clamp(2 * count() - i) }))]);
  const measured = (k, at) => M.text(k, 'x-coordinate of center of mass', { at, size: 0.382, align: 'left', color: RED });
  const first = () => machine('first', { g: one, color: YELLOW, name: RED, at: () => named() ? [-4.615, -1.496] : [-4.511, -1.4], unit: ui.untrack(named) ? 0.8 : 1, span: ui.untrack(named) ? [2.5, 2.5] : [2.1, 2.1], speedAt: () => named() ? [-6.63, 0.355] : [-6.53, 0.53], labels: counted('first', '3 beats/second'),
    title: [M.text('title', T`x\text{-coordinate for center of mass}`, { at: () => named() ? [0.62, -0.24] : [-0.11, 0.21], size: () => named() ? 0.39 : 0.415, align: 'left', color: RED }), ui.when(named, () => M.text('almost', '“Almost Fourier Transform”', { at: [-0.08, 0.22], size: 0.493, align: 'left' }))] });

  // Two notes, each on its own axes, come together in one graph.
  const pair = () => {
    const graph = (k, a, b, color, y) => timeGraph(M, k, { g: { at: (t) => 0.55 + 0.5 * wave(a)(t) + together() * (0.55 + 0.5 * wave(b)(t)) }, color: hue(color, GREEN, together), at: y, until: k === 'low' ? () => END * part(second(), 0, 1) : END });
    const move = (a, b) => () => mix(a, b, together()), low = graph('low', 3, 2, YELLOW, move([-6.415, -1.526], [-6.415, 1.489])), sum = machine('sum', { g: both, color: GREEN, at: () => [-4.615, -1.333], unit: 0.8, span: [2.5, 2.7], speedAt: () => [-6.63, 0.4], seen: set, straight: true, title: measured('sum title', [1.11, -0.84]), labels: () => [] });
    return [ui.when(() => together() < 1, () => [graph('high', 2, 3, PINK, [-6.415, 1.489]).items, M.fade('low axes', () => part(second(), 0.2, 1), () => low.items.slice(0, -1)), low.items.slice(-1)], () => sum),
      M.text('2 Hz', '2 Hz', { at: move([0.185, 2.56], [-0.68, 3.45]), color: PINK, opacity: () => part(names(), 1, 2) }), M.text('3 Hz', '3 Hz', { at: move([0.185, -0.444], [1.05, 3.45]), color: YELLOW, opacity: () => clamp(names()) }), M.text('plus', '+', { at: move([0.5, 2.9], [0.185, 3.45]), color: GREEN, opacity: together }),
      M.fade('recalled', recalled, () => { const N = M.inner({ y: -1.563, s: 0.5285 }); return [M.box('recalled box', [-3.78, -3.69, 3.78, 0.58], { color: WHITE, w: 6, fill: '#000000' }), notes(N, 'two', 2.85, [{ y: 3.055, s: 1 }, { y: 0.465, s: 1, f: 1.4, name: 'D294', color: PINK }, { y: -2.14, s: 1, f: 2.1, name: 'A440', color: YELLOW }], GREEN, blended)]; })];
  };

  // Notes that swell and fade, and the sum of them above, heard up to `played`. They are all at their highest at `peak`; `risen` is how far copies of them have gone up into the sum.
  const notes = (N, k, peak, rows, color, risen) => {
    const swell = (t) => 1 / (1 + Math.abs((t - 5) / 3.5) ** 12), tone = (r) => (t) => (r.s === 1 ? 0.35 : 0.172) * swell(t) * Math.cos(TAU * r.f * (t - peak)), parts = rows.slice(1).map(tone), sum = (t) => parts.reduce((v, f) => v + f(t), 0), X = (t) => -6.415 + t, size = rows.length > 3 ? 0.249 : 0.495;
    const whole = (key, f, y, c, o) => N.curve(`${k} ${key}`, (t) => [X(t), y() + f(t)], [0, 10], { color: c, n: 700, ...o }), now = (key, f, y) => N.line(`${k} now ${key}`, () => [X(played()), y], () => [X(played()), y + f(played())], { w: 5, opacity: () => played() < 10 ? 1 : 0 });
    return [rows.map(({ y, s }, i) => { const a = y - 0.748 * (i ? s : 1) + (s < 1 ? 0.004 : 0); return [N.line(`${k} x ${i}`, [-6.615, a], [3.585, a], { color: GREY }), N.line(`${k} y ${i}`, [-6.415, a - s], [-6.415, a + s], { color: GREY }), N.dashed(`${k} middle ${i}`, [-6.415, y], [3.585, y], { w: 2 }),
      [-1, -0.5, 0.5, 1].map((v) => N.line(`${k} tick ${i} ${v}`, [-6.515, a + s * v], [-6.315, a + s * v], { color: GREY })), Array.from({ length: 10 }, (_, t) => N.line(`${k} tick ${i} x ${t}`, [X(t + 1), a - 0.05 * s], [X(t + 1), a + 0.05 * s], { color: GREY }))]; }),
      N.text(k + ' pressure', 'Pressure', { at: [-6.874, 3.548], size: 0.397, align: 'left' }), N.text(k + ' time', 'Time', { at: [2.444, rows[0].y - 1.27], size: 0.397, align: 'left' }),
      rows.slice(1).map((r, i) => [whole(r.name, parts[i], () => r.y, r.color), N.text(`${k} ${r.name} name`, r.name, { at: [-1.415, r.y + (r.s < 1 ? 0.302 : 0.435)], size, color: r.color }), now(r.name, parts[i], r.y),
        ...(risen ? [ui.when(() => risen() > 0 && risen() < 1, () => N.curve(`${k} ${r.name} rising`, (t) => [X(t), mix(r.y + parts[i](t), rows[0].y + sum(t), risen())], [0, 10], { color: hue(r.color, color, risen), n: 700 })), N.line(`${k} ${r.name} kept`, [X(peak), r.y], [X(peak), r.y + 0.35]), N.line(`${k} ${r.name} laid`, [X(peak), rows[0].y + 0.35 * (1 - i)], [X(peak), rows[0].y + 0.35 * (2 - i)], { color: r.color })] : [])]),
      M.fade(k + ' above', () => risen ? risen() >= 1 ? 1 : 0 : 1, () => [whole('sum', sum, () => rows[0].y, color, { w: 2, opacity: 0.65 }), N.curve(k + ' heard', (t) => [X(t), rows[0].y + sum(t)], [0, () => clamp(played(), 0, 10)], { color, n: () => 2 + 70 * played() }), now('sum', sum, rows[0].y)])];
  };
  const chord = () => notes(M, 'chord', 7.14, [{ y: 3.052, s: 1 }, { y: 0.926, s: 0.5, f: 1.3995, name: 'D294', color: PINK }, { y: -0.37, s: 0.5, f: 2.1, name: 'A440', color: YELLOW }, { y: -1.622, s: 0.5, f: 1.672, name: 'F349', color: TEAL }, { y: -2.919, s: 0.5, f: 2.514, name: 'C523', color: RED }], BLUE);

  // Three signals on the left, the almost transform of each on the right. A graph is at home on the left at 0, and on the right, transformed, at 1.
  const ROW = [2.622, 0.689, -2.244], SIGNAL = [wave(2), wave(3), (t) => wave(2)(t) + wave(3)(t)], HUE = [PINK, YELLOW, GREEN], LONG = 8, sinc = (x) => Math.abs(x) < 1e-9 ? 1 : Math.sin(x) / x, lump = (n) => (f) => sinc(TAU * (f - n) * LONG) + sinc(TAU * (f + n) * LONG), FOUND = [lump(2), lump(3), (f) => lump(2)(f) + lump(3)(f)];
  const diagram = () => {
    const a = aside, N = M.inner({ x: () => -3.644 * a(), y: () => 1.867 * a(), s: () => 1 - 0.5303 * a() });
    /** What row i holds, `over` of the way to the right, and `down` of the way to the sum below it. */
    const graph = (k, i, over, down = () => 0) => {
      const y = () => mix(ROW[i], ROW[2], down()), o = () => [mix(-6.704, 1.926, over()), y()], w = () => mix(2.4, 1.121, over()), c = hue(GREY, TEAL, over), at = (x, v) => () => [o()[0] + x(), o()[1] + v], short = () => mix(4.756, 4.68, over());
      const tick = (key, x, h, on) => N.line(`${k} ${key}`, () => [o()[0] + x * w(), y() - h], () => [o()[0] + x * w(), y() + h], { color: c, opacity: on }), left = () => 1 - over();
      return [N.arrow(k + ' x', at(() => -0.16, 0), at(short, 0), { color: c, tip: 0.2 }), N.arrow(k + ' y', () => [o()[0], y() - mix(0.8, 0.163, over())], () => [o()[0], y() + mix(1, 0.8, over())], { color: c, tip: 0.2 }),
        [1, 2, 3, 4, 5, 6, 7].map((n) => tick(`time ${n}`, n / 4, n === 4 ? 0.156 : 0.08, left)), [1, 2, 3].map((n) => tick(`frequency ${n}`, n, 0.08, over)), [-2, -1, 1].map((n) => N.line(`${k} up ${n}`, () => [o()[0] - 0.08, y() + 0.4 * n], () => [o()[0] + 0.08, y() + 0.4 * n], { color: c, opacity: left })),
        N.text(k + ' 1', '1', { at: () => [o()[0] + w(), y() - 0.407], size: 0.3, opacity: () => 1 - 2 * over() }),
        N.curve(k + ' curve', (q) => { const s = (f) => mix(f[i](q), f[2](q), down()), v = over() < 1 ? 0.4 * mix(SIGNAL[i](1.9 * q), SIGNAL[2](1.9 * q), down()) : 0, u = over() > 0 ? 0.6 * mix(FOUND[i](4 * q), FOUND[2](4 * q), down()) : 0; return [o()[0] + q * mix(4.56, 4.484, over()), y() + mix(v, u, over())]; }, [0, 1], { color: () => ui.mix(ui.mix(HUE[i], GREEN, down()), RED, over()), n: 500 }),
        ...(i === 0 ? [N.text(k + ' time', 'Time', { at: at(() => mix(3.267, 3.5, over()), -0.407), size: 0.293, align: 'left', opacity: () => left() * (1 - down()) }), N.text(k + ' frequency', 'Frequency', { at: at(() => mix(3.1, 3.356, over()), -0.444), size: 0.293, align: 'left', opacity: () => over() * (1 - down()) })] : [])];
    };
    const gone = (i) => () => clamp(transformed() - i), over = (i) => () => part(gone(i)(), 0.04, 1), zero = () => 0, full = () => 1, falling = (k, over, down) => [ui.when(() => down() > 0, () => [0, 1].map((i) => ui.when(() => i === 0 || down() < 1, () => graph(`${k} ${i}`, i, over, down))))];
    const added = (k, u, x, from, to, label, words) => M.fade(k, u, () => [N.arrow(k + ' arrow', [x, from], [x, to], { w: 7, to: () => part(u(), 0.45, 0.9) }), N.text(k + ' word', 'Sum', { at: [label, words], size: 0.365, align: 'left', write: u })]);
    // A yellow pane: along the line, then about the peak, then about the same peak in the sum.
    const pane = (n) => M.fade(`pane ${n}`, () => clamp(marked() - n), () => N.shape(`pane of ${n}`, () => { const m = marked(), wide = ease(part(m, n, n + 1)), up = ease(part(m, 2 + n, 3 + n)), x = 1.926 + 1.121 * (2 + n), y = mix(ROW[n], ROW[2], ease(part(m, 4, 5))), c = mix(4.267, x, up), h = mix(2.444 * wide, 0.104, up), lo = mix(-0.14 * wide, -0.081, up), hi = mix(0.14 * wide, 0.69, up); return [[c - h, y + lo], [c + h, y + lo], [c + h, y + hi], [c - h, y + hi]]; }, { fill: '#ffff00', opacity: 0.5 }));
    return [ui.when(() => a() > 0, () => N.box('diagram box', [-7.08, -3.98, 7.08, 3.98], { color: WHITE, w: () => 6 / (1 - 0.53 * a()), fill: '#000000' })),
      graph('signal 0', 0, zero), graph('signal 1', 1, zero), falling('signals', zero, () => ease(signals())), falling('spectra', full, () => ease(spectra())),
      N.text('intensity', 'Intensity', { at: [-6.512, 3.541], size: 0.293, align: 'left' }), [0, 1].map((i) => N.text(`hz ${i}`, `${i + 2} Hz`, { at: [-4.43, ROW[i] + 0.497], size: 0.365, color: HUE[i] })),
      [0, 1, 2].map((i) => ui.when(() => gone(i)() > 0 && (i < 2 || gone(i)() < 1), () => graph(`transform ${i}`, i, over(i)))),
      [0, 1, 2].map((i) => M.fade(`way ${i}`, gone(i), () => [N.arrow(`way arrow ${i}`, [-1.644, ROW[i]], [1.489, ROW[i]], { w: 7, to: () => part(gone(i)(), 0.4, 0.9) }), N.text(`way word ${i}`, 'Almost-Fourier', { at: [-0.074, ROW[i] + 0.733], size: 0.293, write: () => part(gone(i)(), 0, 0.7) }), N.text(`way word ${i} 2`, 'transform', { at: [-0.074, ROW[i] + 0.37], size: 0.293, write: () => part(gone(i)(), 0.45, 1) })])),
      added('signals sum', signals, -4.43, 0.185, -1.044, -4.06, -0.556), added('spectra sum', spectra, 4.17, 0.459, -1.17, 4.526, -0.481), pane(0), pane(1)];
  };

  // A chord is drawn apart: a copy of it sinks down, and by the time it has come to its place only one of its waves is left.
  const PARTS = [[10, 1], [5, 0.72], [4, 0.5], [3, 0.35], [1, 0]], chordAt = (t) => PARTS.reduce((v, [f]) => v + 0.1 * wave(f)(t), 0), across = (t) => [-6.378 + 4.793 * t, 0];
  const apart = () => [M.curve('whole chord', (t) => [across(t)[0], 3.004 + chordAt(t)], [0, 2.5], { n: 900 }), M.dashed('under it', [-6.378, 2.274], [5.611, 2.274]),
    PARTS.map(([f, t], i) => { const u = () => clamp(pulled() - i), c = ui.mix(BLUE, RED, t); return ui.when(() => u() > 0, () => M.curve(`wave ${f}`, (x) => [across(x)[0], mix(3.004 + chordAt(x), -2.48 + i * 1 + 0.25 * wave(f)(x), u())], [0, 2.5], { color: () => ui.mix(YELLOW, c, u()), n: 900 })); })];
  // Paint that was stirred, less the nearer to the rim.
  const paint = () => { const turn = () => 3.15 * mixed(), blot = () => 0.19 * mixed(), edge = (i, r) => { const q = -1.396 + i * Math.PI / 2 + turn() * 2 / r; return [r * Math.cos(q), r * Math.sin(q)]; }, radii = () => Array.from({ length: 260 }, (_, k) => { const a = Math.max(0.02, blot()); return 1 / mix(0.5, 1 / a, k / 259); });
    return [...['#7cb360', '#50b8dd', '#ff7050', '#ffef00'].map((c, i) => M.shape(`paint ${i}`, () => { const rs = radii(), rim = Array.from({ length: 24 }, (_, k) => edge(i + 1 - (k + 1) / 24, 2)); return [...[...rs].reverse().map((r) => edge(i, r)).concat([]), ...rim.reverse(), ...rs.map((r) => edge(i + 1, r))]; }, { fill: c })), M.circle('blot', { r: blot, fill: '#a9a860', color: 'none' })]; };

  // Three who listen and one who explains. Their arms and legs are bent in from where the creatures of the kit have them: `warp` says where a point of a part goes, in heights of the body.
  const there = () => aside() > 0 ? 1 : talk(), speaks = () => Math.max(part(answer(), 0.1, 0.5), part(next(), 0.3, 0.7), part(ponder(), 0.1, 0.5)), shows = () => part(formula(), 0, 0.4);
  const body = (key, side, warp, o) => creature({ ...M, shape: (k, pts, more) => M.shape(k, () => { const [a, b] = val(o.at), h = val(o.height); return pts().map(([x, y]) => { const u = (x - a) / h * side, v = (y - b) / h; return [a + side * h * (k.includes('leg') ? u - (k.endsWith('1') ? 0.1 : 0.04) * (1 - v) : k.endsWith('bar') ? warp(u) : u), y]; }); }, more) }, key, { ...o, flip: side < 0 });
  const listener = (color, i) => body(`listener ${i}`, -1, (x) => { const m = mood(), calm = x > 0 ? 0.84 * x : x; return m >= 0 ? mix(calm, i === 1 && formula() === 0 ? calm : x > -0.33 ? 0.62 * x - 0.125 : x, m) : mix(calm, x > -0.16 ? 0.73 * x - 0.043 : x > -0.33 ? x : 0.7 * x - 0.1, -m); },
    { at: () => [-5.685 + 2.756 * i, -3.49 + 0.11 * clamp(mood()) - 0.05 * clamp(-mood())], height: () => 2.12 - 0.09 * clamp(mood()) + 0.09 * clamp(-mood()), color, look: [1, 0.4], blink: () => 0.35 * clamp(-mood()), pose: () => mood() < 0 ? ['flat droop', 'flat chin', -mood()] : ['flat droop', i === 1 && formula() === 0 ? 'raise hang' : 'flat head', mood()] });
  const explainer = () => [body('explainer', 1, (x) => x < 0 ? x : x * mix(0.84, ponder() > 0 ? 0.65 : 1, speaks()), { at: [5.45, -3.49], height: 2.667, look: [-1, 0], pose: () => ponder() > 0 ? ['raise droop', 'raise raise', speaks()] : speaks() > 0 ? [next() > 0 ? 'raise droop' : 'flat droop', 'raise hang', speaks()] : ['flat droop', 'raise droop', shows()] }),
    M.fade('mouth', () => part(speaks(), 0.4, 0.6), () => M.shape('open mouth', Array.from({ length: 17 }, (_, i) => [4.89 + 0.165 * Math.cos(i / 16 * Math.PI), -1 - 0.11 * Math.sin(i / 16 * Math.PI)]), { fill: '#000000' }))];
  /** What someone says: [x0, y0, x1, y1] and the point it comes from. It is drawn from the foot of its tail, over the tip and round. */
  const says = (k, [x0, y0, x1, y1], to, lines, write, size = 0.5) => { const x = (x0 + x1) / 2, y = (y0 + y1) / 2, a = (x1 - x0) / 2, b = (y1 - y0) / 2, side = Math.sign(to[0] - x), foot = (u) => -Math.PI / 2 + Math.asin(u), from = foot(0.065), rim = Array.from({ length: 91 }, (_, i) => { const q = from - (2 * Math.PI - foot(0.27) + from) * i / 90; return [x + side * a * Math.cos(q), y + b * Math.sin(q)]; }), pts = [rim[90], to, ...rim];
    return ui.when(() => write() > 0, () => [M.shape(k + ' ground', pts, { fill: '#000000', opacity: () => part(write(), 0.4, 0.5) }), M.poly(k + ' rim', pts, { w: 3, to: () => part(write(), 0.07, 0.5) }), lines.map((l, i) => M.text(`${k} ${i}`, l, { at: [x, y + (lines.length > 1 ? 0.09 - 0.6 * i : -0.195)], size, write: () => lines.length > 1 ? part(write(), 0.35 * i, 0.65 + 0.35 * i) : write() }))]); };
  const talking = () => [['#209fce', '#156d8b', '#50bae0'].map(listener), explainer(), M.fade('question', question, () => says('question', [-1.91, -0.3, 6.1, 1.755], [-1.31, -1.104], ['“Almost” Fourier transform?'], () => 1, 0.483)),
    says('answer', [-2.465, 0.466, 4.015, 2.955], [3.54, -0.511], ['We’ll get to the real', 'one in a few minutes'], answer, 0.515), says('next', [-3.437, 0.341, 4.096, 2.474], [3.533, -0.489], ['Consider sound editing…'], next), says('ponder', [-0.19, 0.49, 4.015, 3.052], [3.71, -0.52], ['Pause and', 'ponder!'], ponder),
    M.fade('formula', () => formula() > 0 && formula() < 2 ? 1 : 0, () => M.text('the real one', T`\hat g(f)=\int_{-\infty}^{\infty}g(t)e^{-2\pi ift}dt`, { size: 0.524, at: () => { const u = clamp(formula() - 1), v = 1 - u, s = -0.36 * (15 * u * u * v ** 4 + 20 * u ** 3 * v ** 3) + 15 * u ** 4 * v * v + 6 * u ** 5 * v + u ** 6; return [0.43 + 13 * s, 0.2 - 2 * s]; }, write: () => clamp(1.25 * formula()) }))];

  const show = (name, make) => ui.when(() => scene() === name, make);
  return { scene: [
    M.fade('those who talk', there, talking),
    M.fade('what is shown', () => 1 - talk(), () => [
      show('first', () => ui.when(named, first, first)),
      show('second', () => machine('second', { g: one, color: hue(YELLOW, PINK, () => 3 - beats()), at: () => [-4.511, -1.4], speedAt: () => [-6.53, 0.3], title: measured('second title', [-0.296, -0.52]), labels: (A) => [counted('second', '2 beats/second')(), halves(A)] })),
      show('chord', chord), show('pair', pair), show('diagram', diagram), show('apart', apart), show('paint', paint),
    ]),
  ] };
});
