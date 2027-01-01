import { BLUE, BLUE_D, BLUE_E, RED, T, TEAL, WHITE, YELLOW, clamp, ease, mix, part, pulse, stage } from 'stage';
import { signal, speed, spectrum, wound } from 'machine';
import { creature } from 'creatures';

defineModel((inputs, ui) => {
  const { scene, recording: play, listen, scowl, trace, transform, highlight, width, gain, inverse, reconstruct, question, ponder, blink, exchange, clear, bend, winding } = inputs;
  const M = stage(ui), left = -6.415, blush = '#e69caf', rose = '#d45b9b';
  const recording = () => ease(part(play(), 0.524, 1));

  // A slightly narrower stance and a shorter reach when the listener covers both ears.
  const pi = (key, { at: [x, y], height: h, flip = false, ears = () => 0, puzzled = () => 0, reach = 0.12, ...face }) => {
    const sign = flip ? 1 : -1;
    const fit = ([a, b], limb) => {
      const u = sign * (a - x) / h, v = (b - y) / h;
      if (limb) {
        const dx = u > 0.18 ? -0.021 - 0.024 * (2 * v - 1) ** 2 : 0.024 - 0.05 * v - 0.09 * ease((v - 0.1) / 0.54);
        return [a + sign * h * dx, b];
      }
      const hand = clamp((0.06 - u) / 0.43);
      const dx = -0.072 - (reach + 0.11 * ears()) * (u - 0.23) + hand * (0.055 + puzzled() * 0.19);
      return [a + sign * h * dx, b + h * (hand * (0.065 * puzzled() - (reach > 0 ? 0.03 : 0)) - 0.33 * ears() * Math.max(0, v - 0.99))];
    };
    const fitted = (draw) => (k, points, style) => draw(k, () => {
      const p = points(), limb = p.some(([, b]) => b < y + 0.3 * h);
      return p.map((q) => fit(q, limb));
    }, style);
    return creature({ ...M, shape: fitted(M.shape), poly: fitted(M.poly) }, key, { at: [x, y], height: h, flip, ...face });
  };
  const classroom = (asking) => {
    const [x, y, rx, ry, angle, tip] = asking ? [0.82, 0.75, 2.72, 1.03, -1.74, [-1.51, -1.26]] : [0.33, 1.41, 3.77, 1.07, -1.4, [3.53, -0.49]];
    const edge = Array.from({ length: 101 }, (_, i) => { const a = angle + 0.105 + i * (2 * Math.PI - 0.21) / 100; return [x + rx * Math.cos(a), y + ry * Math.sin(a)]; });
    return [
      ...[BLUE_D, BLUE_E, BLUE].map((color, i) => pi('student ' + i, {
        color, flip: true, at: [-5.52 + 2.75 * i, -3.49], height: asking ? 2.15 : 2.18,
        reach: asking ? -0.01 : 0.2, puzzled: () => asking && i !== 1 ? ponder() : 0,
        pose: () => !asking ? 'flat chin' : i === 1 ? ['flat raise', 'raise droop', ponder()] : ['flat droop', 'flat head', ponder()],
        look: () => asking && i === 2 ? mix([1, 0.3], [-1, 1], pulse(question() * 0.5 + ponder() * 0.5)) : [1, 0.35],
      })),
      pi('teacher', { at: [5.25, -3.48], height: 2.67, reach: 0, pose: asking ? 'flat droop' : 'flat hang', look: [-1, 0], mouth: asking ? 'flat' : 'open', blink: () => pulse(blink()) }),
      M.poly('bubble', [tip, ...edge, tip], { w: 3, to: asking ? () => clamp(2 * question()) : 1 }),
      M.text('remark', asking ? 'Inverse Fourier?' : 'Consider sound editing…', { at: [x, y - 0.17], size: asking ? 0.49 : 0.5, write: asking ? question : 1 }),
    ];
  };

  // Repeated pressure fronts spread and die away as the cone moves.
  const speaker = () => {
    const cone = [0, -2.72], wince = () => ease(part(listen(), 0.2, 0.3)), thinking = () => ease(part(trace(), 0.035, 0.12));
    // The same burst plays more slowly as the trace is drawn.
    const broadcast = () => trace() > 0 ? (trace() - 0.403) * 4.39 : 0.77 * recording() + 4 * listen() - 1.704;
    const beats = [0, 0.157, 0.187, 0.28, 0.306, 0.375, 0.417, 0.457, 0.56, 0.61, 0.745, 0.76];
    const fronts = [...beats, 0.842, ...beats.map((t) => 1.684 - t)];
    return [
      pi('listener', { ears: () => wince() * (1 - scowl()), at: [-5.26, -3.52], height: 2.74, flip: true, color: BLUE_E,
        pose: () => scowl() ? thinking() ? ['raise raise', 'flat chin', thinking()] : ['head head', 'raise raise', scowl()] : ['flat droop', 'head head', wince()],
        look: () => mix([1 - wince() + scowl(), -0.4], [1, 1], thinking()), mouth: () => scowl() > 0.4 && thinking() < 0.7 ? 'sad' : 'flat',
        blink: () => Math.max(pulse(part(scowl(), 0.35, 0.6)), pulse(part(trace(), 0.19, 0.25)), 0.22 * thinking()) }),
      M.box('cabinet', [-0.605, -3.33, 0.605, -1.515], { color: WHITE, w: 5 }),
      ...[-0.45, 0.45].map((x) => [M.line('stand ' + x, [x, -3.33], [x, -3.48], { w: 5 }), M.line('foot ' + x, [x - 0.08, -3.48], [x + 0.08, -3.48], { w: 5 })]),
      M.circle('tweeter', { at: [0, -1.82], r: 0.15, w: 5 }), M.circle('woofer', { at: cone, r: 0.45, w: 5 }),
      M.circle('cap', { at: cone, r: 0.075, w: 5 }), M.circle('glint', { at: cone, r: 0.3, to: 0.25, w: 5 }),
      ...fronts.map((delay, i) => {
        const spread = () => 1 / (1 + Math.exp(-2.6 * (broadcast() - delay)));
        return M.circle('wave ' + i, { at: cone, r: () => 7 * spread(), w: () => 5 * (1 - spread()), opacity: () => (1 - part(trace(), 0.87, 1)) * clamp(30 * (spread() - 0.01)) * (1 - spread()) });
      }),
    ];
  };

  // Fifteen units contain whole periods of every tone. Twice the real mean at a tone gives its cosine coefficient.
  const tones = [1, 1.4, 2, 2.4, 6], whistle = tones[4], original = signal(tones.map((f) => [1, f]), 0);
  const edited = ui.derived(() => signal(tones.map((f) => [2 * original.mean(f, 15)[0] * (f === whistle ? gain() : 1), f]), 0));
  const frequency = (f) => 2 * edited().mean(f, 15)[0];
  const down = () => ease(part(transform(), 0, 0.435)), up = () => ease(reconstruct());
  const time = M.axes('recording', { at: [left, 2.355], w: 2,
    x: { to: 12, past: 0.27, name: 'Time', nameAt: [5, 1.8] },
    y: { from: -2, to: 2, unit: 0.45, before: 0, past: 0.26, name: 'Intensity', nameAt: [-6.13, 3.25] } });
  const freq = M.axes('frequencies', { at: () => mix([left, 2.355], [left, -1.8], down()), color: TEAL,
    x: { to: 7, step: 2, unit: 1.75, past: 0.25, name: 'Frequency', nameAt: () => mix([5, 1.8], [4.42, -2.5], down()) },
    y: { to: 2, step: 3, past: 0.25 } });
  const label = (key, x, color, amount, reverse) => [
    M.arrow(key, reverse ? [-0.72, -0.61] : [-0.4, 1.61], reverse ? [-0.82, 1.61] : [-0.3, -0.61], { w: 7, color, to: () => ease(part(amount(), 0.12, 0.45)) }),
    M.text(key + ' name', reverse ? 'Inverse Fourier' : 'Fourier', { at: [x, 0.63], color, write: () => part(amount(), 0, 0.7) }),
    M.text(key + ' kind', 'transform', { at: [x, 0.03], color, write: () => part(amount(), 0.35, 1) }),
  ];
  const studio = () => [
    M.fade('class', () => 1 - recording(), () => classroom(false)),
    M.fade('playback', () => recording() * (1 - part(down(), 0.6, 1)), () => ui.group({ key: 'leaving', y: () => M.S() * 4 * down(), children: speaker().flat(Infinity) })),
    M.fade('voltage', () => ease(part(trace(), 0, 0.13)), () => time.items),
    ui.when(() => trace() > 0, () => time.graph('sound', (x) => original.at(x / 2) / 3, [0, () => 12 * mix(clamp(trace() / 0.8), ease(trace() / 0.8), 0.72)], { color: BLUE, n: 900, w: () => 4 - 3 * up(), opacity: () => 1 - 0.57 * up() })),
    M.fade('analysis', () => clamp(15 * transform()), () => [
      M.fade('scale', () => clamp(5 * down()), () => freq.items), label('forward', 1.115, WHITE, transform, false),
      M.curve('spectrum', (u) => mix([left + 12 * u, freq.P(0, 0)[1] + 0.15 * original.at(6 * u)], freq.P(7 * u, frequency(7 * u)), down()), [0, 1], { n: 1600, color: () => ui.mix(BLUE, RED, down()) }),
      M.fade('selection', highlight, () => {
        const box = () => { const [x, y] = freq.P(whistle, 0), h = width() / 2; return [x - h, y - 0.1 * gain(), x + h, y + 1.1 * gain()]; };
        return [M.box('outline', box, { w: 2, to: () => clamp(2 * highlight()), opacity: () => 1 - part(highlight(), 0.55, 0.85) }),
          M.box('band', box, { fill: YELLOW, w: 0, opacity: () => 0.5 * part(highlight(), 0.55, 0.9) })];
      }),
    ]),
    M.fade('synthesis', inverse, () => label('reverse', -2.81, blush, inverse, true)),
    ui.when(() => reconstruct() > 0, () => M.curve('cleaned', (u) => mix(freq.P(7 * u, frequency(7 * u)), time.P(12 * u, edited().at(6 * u) / 3), up()), [0, 1], { color: () => ui.mix(RED, BLUE, up()), n: 1200 })),
  ];

  const machine = () => {
    const tone = signal([[1, 2]], 0), spike = { at: (f) => tone.mean(f, 5)[0] };
    // Wind the actual first plot. Midpoint quadrature gives both coordinates, including the one we don't plot.
    const N = 400, samples = Array.from({ length: N }, (_, i) => { const f = (i + 0.5) * 5 / N; return [f, spike.at(f)]; });
    const mean = (s) => {
      let x = 0, y = 0;
      for (const [f, height] of samples) { const angle = -2 * Math.PI * f * s; x += height * Math.cos(angle); y += height * Math.sin(angle); }
      return [x / N, y / N];
    };
    // Undo the two divisions by the interval length for the readout. Sample once for the whole sweep.
    const sweep = Array.from({ length: 601 }, (_, i) => 25 * mean(i / 120)[0]);
    const response = (s) => { const i = clamp(120 * s, 0, 600); return mix(sweep[Math.floor(i)], sweep[Math.ceil(i)], i % 1); };
    const H = M.axes('input', { at: [left, 2.304], tick: 0.1,
      x: { to: 5, unit: 2.5, step: 1, small: 0.25, labels: [1, 2, 3, 4], gap: 0.365, past: 0.25 },
      y: { from: -1, to: 1, unit: 0.8, before: 0.4, past: 0.65 } });
    const plot = spectrum(M, 'output', { at: [-0.644, -2], box: [-1.86, -3.33, 6.86, -0.42], low: -0.5, high: 0.5, labels: [-0.5, 0, 0.5], title: '', f: winding,
      color: rose, g: { mean: (s) => [response(s)] } });
    const centre = [-4.365, -1.47], onPlane = ([x, y]) => [centre[0] + 1.5 * x, centre[1] + 1.5 * y];
    const wrap = () => ease(bend()), reset = () => ease(part(bend(), 0, 0.16));
    return [
      H.items, plot.items,
      M.text('title', T`x\text{-coordinate for center of mass}`, { at: [-0.095, -0.92], align: 'left', size: 0.4, color: RED }),
      M.plane('grid', [-1.5, 1.5, -1.1, 1.1], { at: centre, unit: 1.5, faint: 0.14 }),
      M.circle('unit', { at: centre, r: 1.5, w: 2, dash: [0.075, 0.075] }),
      M.text('centre name', 'Center of mass', { at: [-4.365, -3.48], color: RED }),
      ui.when(() => exchange() < 1, () => M.curve('two beats', (t) => { const [x, y] = H.P(t, tone.at(t)); return [x - 11.65 * exchange(), y + 3.5 * exchange()]; }, [0, 5], { n: 500 })),
      ui.when(() => clear() < 1, () => M.curve('flower', (t) => { const [x, y] = onPlane(wound(tone, t, 5)); return [x - 5 * ease(clear()), y + 1.5 * ease(clear())]; }, [0, 1], { n: 700, w: 9 })),
      speed(M, 'rate', () => 5 * (1 - reset()) + winding(), { at: [left, 0.4] }),
      M.fade('first reading', () => 1 - clamp(6 * exchange()), () => M.dot('end', plot.P(5, spike.at(5)), { r: 0.05 })),
      M.curve('first transform', (f) => mix(plot.P(f, spike.at(f)), H.P(f, 2 * spike.at(f)), exchange() * (1 + 0.34 * (1 - exchange()))), [0, 5], { n: 700, color: RED }),
      ui.when(() => bend() > 0, () => M.curve('wound spike', (f) => mix(H.P(f, 2 * spike.at(f)), onPlane(wound(spike, f, winding()).map((v) => 2 * v)), wrap()), [0, 5], { n: 1100, color: RED })),
      M.dot('balance', () => onPlane(mean(winding()).map((v) => v * reset())), { color: () => ui.mix(RED, rose, reset()) }),
    ];
  };
  return { scene: [ui.when(() => scene() === 'studio', studio), ui.when(() => scene() === 'class', () => classroom(true)), ui.when(() => scene() === 'machine', machine)] };
});
