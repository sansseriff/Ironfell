// Moving the ends of a recording, and stretching a pulse in time.
import { BLUE, BLUE_D, BLUE_E, BROWN, GREY, RED, T, TEAL, WHITE, YELLOW, clamp, ease, mix, part, pulse, stage, width } from 'stage';
import { signal, timeGraph, winding as wind } from 'machine';
import { LISTENERS, bubble, classroom, creature } from 'creatures';

defineModel((inputs, ui) => {
  const { scene, expand, winding, reaction, interval, boxed, limits, scale, more, emphasis, stretch, inset, choice, subscribe, binge, players, rows } = inputs;
  const M = stage(ui), edge = 64 / 9, colors = { freq: RED, time: YELLOW };
  const shot = (name, draw) => ui.when(() => scene() === name, draw);

  const remark = () => [
    classroom(M, ['hesitate', 'glad', 'sceptic'].map((pose) => ({ pose: () => ['rest', pose, part(reaction(), 0.6, 0.9)], look: [0.9, 0.35] })), { pose: 'speak' }),
    bubble(M, 'note', { box: [-0.593, 0.474, 4.015, 2.956], to: [3.67, -0.519], lines: ['Just one', 'small note...'] })];
  const emphatic = () => [
    classroom(M, [0, 1, 2].map(() => ({ pose: () => ['rest', 'glad', emphasis()], look: [0.9, 0.35] })), { pose: () => ['cheer', 'welcome', emphasis()] }),
    bubble(M, 'note', { box: () => mix([-2.245, 0.33, 4.04, 2.39], [-0.5, 0.33, 3.97, 2.39], emphasis()), to: [3.64, -0.5], lines: () => [emphasis() < 0.5 ? 'Much more to say...' : 'SO MUCH!'] })];

  // The small window on the previous example opens to fill the screen.
  const recap = () => {
    const s = () => mix(0.63, 1, 0.04 * part(winding(), 2.037, 2.104) + 0.96 * expand()), A = M.inner({ s, y: () => -1.03 * (1 - expand()) });
    const g = signal([[0.5, 2], [0.5, 3]]), ink = '#a4c48c', at = [-4.511, -1.4];
    const F = A.axes('spectrum', { at: [2.1, 1.5], color: TEAL, x: { unit: 1, to: 5, past: 0, tip: 0, labels: [1, 2, 3, 4], gap: 0.38, name: 'Frequency', nameAt: [4.95, 0.6] },
      y: { unit: 0.75, from: -2, to: 2, labels: [-2, 0, 2], digits: 1, gap: 0.17, before: 0 } });
    const value = (f) => g.mean(f, 4.5).map((v) => 4.5 * v), real = (f) => value(f)[0];
    return [formula(), M.box('integrand', [-1.35, 1.96, 3.3, 3.49]),
      A.box('window', [-edge, -4, edge, 4], { fill: '#000000', color: WHITE, w: () => 10 * (1 - expand()) }),
      timeGraph(A, 'recording', { g, end: 4.5, until: 4.5, unit: [1.2, 0.8], color: ink, upAt: [-0.22, 2.03], nameAt: [5.22, -0.5] }).items,
      A.text('function', T`g(\class{t}{t})`, { at: [-3.7, 3.48], colors: { t: ink } }),
      wind(A, 'plane', { at, g, f: winding, circle: 1, w: 1.5, until: 4.5, color: ink }), A.dot('balance', () => value(winding()).map((v, j) => at[j] + v), { color: RED }),
      A.text('output', T`\hat g(\class{freq}{f})`, { at: [-1.72, -0.51], colors }),
      A.fade('pointer', () => 1 - part(winding(), 2.18, 2.23), () => A.arrow('to centre', [-2.4, -0.5], [-4.22, -1.25], { color: RED, w: 6, to: () => part(winding(), 2.06, 2.12) })),
      F.items, F.graph('real', (f) => Math.min(real(f), 2.5 / 0.75), [0, 5], { n: 1000, color: RED }), A.dot('sample', () => F.P(winding(), real(winding())), { r: 0.05 }),
      creature(A, 'guide', { at: [5.267, -3.622], height: 2.793, pose: 'glad' })];
  };

  const formula = () => [
    M.text('answer', T`\hat g(\class{freq}{f})=`, { at: [-3.205, 2.58], align: 'left', size: 0.61, opacity: 0.89, colors }),
    M.text('integral', T`\int`, { at: [-1.28, 2.58], size: 0.6, align: 'left', opacity: 0.91 }),
    M.text('inside', T`g(\class{time}{t})e^{-2\pi i\class{freq}{f}\class{time}{t}}\,dt`, { at: [-0.14, 2.58], align: 'left', size: 0.618, opacity: 0.89, colors }),
    ...[false, true].map((top) => {
      const key = top ? 'upper' : 'lower', x = top ? -0.69 : -0.96, y = top ? 3.24 : 2.04;
      return [M.fade(key + ' variable', () => 1 - clamp(limits()), () => M.text(key, top ? T`t_2` : T`t_1`, { at: [x, y], align: 'left', size: 0.425 })),
        M.fade(key + ' infinite', () => 1 - Math.abs(limits() - 1), () => M.text(key + ' infinity', top ? T`+\infty` : T`-\infty`, { at: [x, y], size: 0.35, align: 'left' })),
        M.fade(key + ' finite', () => limits() - 1, () => M.text(key + ' number', () => (top ? '' : '−') + radius().toFixed(2), { at: [x, y - 0.01], size: 0.35, align: 'left' })),
        M.fade(key + ' highlight', () => Math.min(boxed() - Number(top), 3 - boxed()), () => M.box(key + ' box', [x - 0.03, y - 0.12, x + 0.4, y + 0.31], { color: TEAL, to: () => clamp(boxed() - Number(top)) }))];
    })];

  // The ends approach the sides of the screen as the time axis contracts.
  const unit = () => clamp(scale(), 0.05, 1), half = () => mix(interval(), edge, (1 - unit()) / 0.95), radius = () => half() / unit();
  const recording = () => [
    formula(), M.axes('amplitude', { at: [0, -1], y: { from: -2, to: 2, tip: 0, before: 0, past: 0 } }).items,
    M.line('time', [-edge, -1], [edge, -1], { color: GREY }),
    ui.path({ key: 'seconds', fill: 'none', stroke: GREY, strokeWidth: M.px(4), xy: () => {
      const n = Math.floor(edge / unit()), ticks = [];
      for (let i = -n; i <= n; i++) { const x = M.X(i * unit()); ticks.push(x, M.Y(-1.1), x, M.Y(-0.9), NaN, NaN); }
      return new Float32Array(ticks);
    } }),
    [-8, -6, -4, -2, 2, 4, 6, 8].map((i) => M.fade('label ' + i, () => Math.abs(i * unit()) < 7 ? part(unit(), 0.45, 1) : 0,
      () => M.text('second ' + i, String(i).replace('-', '−'), { at: () => [i * unit(), -1.5], size: 0.38 }))),
    M.curve('sound', (t) => [unit() * t, -1 + (1 + Math.cos(2 * Math.PI * t)) * Math.exp(-0.1 * t * t)], [-edge, edge], { n: 1200 }),
    ...[-1, 1].map((side) => M.line('tail ' + side, () => [side * edge * unit(), -1], [side * edge, -1], { color: YELLOW })),
    M.shape('sampled', () => [[-half(), -1], [half(), -1], [half(), 1.5], [-half(), 1.5]], { fill: TEAL, opacity: 0.45 })];

  // Normalise each bell to its own peak. The two widths are reciprocals.
  const uncertainty = () => {
    const spread = () => Math.max(0.01, stretch()), framed = () => clamp(inset() / 0.86), A = M.inner({ x: () => -0.01 * framed(), y: () => -0.083 * framed(), s: () => mix(1, 0.741, framed()) + 0.21 * choice() });
    return [M.fade('trailer', () => framed() * (1 - clamp(choice() * 2)), () => [
      M.text('next', 'Next video', { at: [0, 3.16], size: 0.5 }),
      ui.when(() => inset() > 0.8, () => M.box('border', [-5.333, -3.095, 5.333, 2.905], { color: WHITE, to: () => part(inset(), 0.8, 0.96) }))]),
      A.text('principle', 'Uncertainty principle', { at: [0, 3.16], opacity: 0.84 }),
      A.arrow('transform', [0, 0.3], [0, -0.7], { w: 7 }), A.text('operator', 'Fourier transform', { at: [0.35, -0.37], align: 'left', opacity: 0.84 }),
      ...[true, false].map((time) => {
        const key = time ? 'pulse' : 'spectrum', y = time ? 0.755 : -2.745;
        const axes = A.axes(key, { at: [-0.125, y], w: 3.7, tick: 0.09, x: { from: -7, to: 7, before: 0, past: 0.27 }, y: { to: 3, unit: 0.6, tip: 0, past: 0 } });
        return [axes.items, axes.graph(key + ' bell', (t) => 2 * Math.exp(-((time ? t / spread() : t * spread()) ** 2)), [-7, 7], { color: time ? YELLOW : RED, n: 600, w: 3.7 })];
      })];
  };

  const invitation = () => [
    creature(M, 'host', { at: [0.23, -2.99], height: 2.72, pose: () => ['ask', 'raise', 'invite', binge() + part(players(), 10, 13)], look: () => [1 - 2 * binge(), -0.3 * (1 - binge())], blink: () => pulse(part(players(), 17, 18.4)) }),
    M.text('subscribe', 'Subscribe', { at: [2.86, 0.27], color: RED, opacity: 0.84 }),
    M.arrow('link', [3.05, 0.08], [5.86, -2.67], { color: RED, w: 7, to: subscribe }),
    M.text('binge', 'Binge', { at: [-2.45, 0.36], color: BLUE, opacity: () => 0.84 * binge() }),
    ...Array.from({ length: 30 }, (_, i) => {
      const fall = () => 1 / (1 + Math.exp(10.6 - (players() - i) / 0.87));
      const y = () => -0.177 - 8 * Math.max(0, fall() - 0.0067);
      const key = 'player ' + i, color = [BLUE_E, BLUE_D, BLUE, BROWN][i % 4];
      return M.fade(key, () => y() > -4.4 ? part(players(), i, i + 3.3) : 0, () => [
        ui.rect({ key: key + ' rim', x: M.X(-3.02), y: () => M.Y(y() + 0.39), width: 128, height: 88, rx: 11, fill: 'none', stroke: color, strokeWidth: 5 }),
        M.shape(key + ' play', () => [[-2.56, y() + 0.16], [-2.56, y() - 0.16], [-2.27, y()]], { fill: color })]);
    })];

  const credits = () => {
    const lines = [
      ['This lesson follows', 'Made anew in Iron', 'How to explore'],
      ['“But what is the', 'The words', 'Read a step'],
      ['Fourier Transform?', 'The programs', 'Drag along the text'],
      ['A visual introduction”', 'The drawings', 'Go back a step'],
      ['by 3Blue1Brown', 'The animations', 'Try it again'],
      ['Chapter', 'Part', 'What to watch'],
      ['Opening', 'The question', 'A tangled signal'],
      ['Opening', 'The goal', 'The notes inside'],
      ['Sounds', 'A single note', 'Air pressure'],
      ['Sounds', 'A chord', 'Waves adding up'],
      ['Sounds', 'A recording', 'The reverse puzzle'],
      ['Winding', 'The circle', 'A turning hand'],
      ['Winding', 'The wire', 'Centre of mass'],
      ['Winding', 'The plot', 'A moving dot'],
      ['Almost Fourier', 'The peaks', 'Matching beats'],
      ['Almost Fourier', 'Two tones', 'Two peaks'],
      ['Editing', 'A whistle', 'A narrow spike'],
      ['Editing', 'A cut', 'A cleaner sound'],
      ['Complex numbers', 'The plane', 'A rotating arrow'],
      ['Complex numbers', 'The product', 'A changing length'],
      ['The transform', 'An integral', 'A sum of arrows'],
      ['The transform', 'The answer', 'Two coordinates'],
      ['Bounds', 'A recording', 'A finite interval'],
      ['Bounds', 'A limit', 'The interval grows'],
      ['Bounds', 'A pulse', 'Two bell curves'],
      ['Beyond sound', 'Uncertainty', 'A trade-off']
    ];
    return [lines.map((line, i) => line.map((word, j) => {
      const key = 'credit ' + j + ' ' + i, y = () => -1.635 + rows() * 0.522 - i * 0.517;
      return M.fade(key, () => y() > -4.31 && y() < -0.28 ? 1 : 0, () => M.text(key + ' line', word, { at: () => [-2.22 + 3.71 * j, y()], size: Math.min(0.374, 3.28 / width(word, 1)), opacity: 0.85 }));
    })), M.shape('mask', [[-edge, -0.41], [edge, -0.41], [edge, 4], [-edge, 4]], { fill: '#000000' }),
      M.dashed('rule', [-edge, -0.41], [edge, -0.41], { w: 3 }),
      M.text('credits', 'Credits', { at: [0, 3.23], size: 0.757, opacity: 0.91 }),
      ...[-1, 1].map((side) => creature(M, 'pi ' + side, { at: [side * 2.893, 3.087], height: 0.608, color: side < 0 ? LISTENERS[1] : BROWN, flip: side < 0, pose: 'doubt', look: [0, 0] }))];
  };

  return { scene: [
    shot('recap', recap), shot('aside', remark),
    shot('signal', () => [M.fade('recording', () => 1 - more(), recording), M.fade('return', more, emphatic)]),
    shot('pulse', () => [M.fade('uncertainty', () => 1 - choice(), uncertainty), M.fade('invitation', choice, invitation)]),
    shot('credits', credits)
  ] };
});
