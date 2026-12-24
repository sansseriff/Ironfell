const minus = t => String(t).replace('-', '−'), bold = { fontSize: 16, fontWeight: 700 };

defineModel(({ T, h, sim }, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
  const card = (key, [x, y, w, h]) => ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true });
  // A label, a value to drag sideways, and a slider under both.
  const control = ([x, y, w], { input, key, label, digits, unit, min, max, snap, mark }) => {
    const pw = 116, ph = 30, px = x + w - pw, ty = y + 42, mid = y + ph / 2, accent = { fill: '@accent', inert: true };
    const value = () => Math.min(max, Math.max(min, input())), part = () => (value() - min) / (max - min), zero = min < 0 ? -min / (max - min) : 0, show = () => minus(input().toFixed(digits));
    const drag = scale => ({ axis: 'x', drives: ui.input(key), value, scale, min, max, snap });
    const uw = ui.measure(unit, { fontSize: 11, fontWeight: 600 }).width + 4, vw = ui.derived(() => ui.measure(show(), bold).width), vx = () => px + (pw - vw() - uw) / 2, mx = () => x + (mark() - min) / (max - min) * w;
    return [
      text(key + '-label', x, y + 15, label, { fontSize: 14, fontWeight: 600, fill: '@ink' }),
      ui.rect({ key: key + '-pill', x: px, y, width: pw, height: ph, rx: 9, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, drag: drag((max - min) / 400) }),
      text(key + '-l', px + 12, mid, '‹', { fontSize: 16, textAnchor: 'middle', ...accent }), text(key + '-r', px + pw - 12, mid, '›', { fontSize: 16, textAnchor: 'middle', ...accent }),
      text(key + '-value', vx, mid + 0.5, show, { ...bold, ...accent }), text(key + '-unit', () => vx() + vw() + 4, mid + 1.5, unit, { fontSize: 11, fontWeight: 600, ...accent }),
      ui.rect({ key: key + '-track', x, y: ty - 2, width: w, height: 4, rx: 2, fill: '@grid', inert: true }),
      ui.rect({ key: key + '-fill', x: () => x + Math.min(part(), zero) * w, y: ty - 2, width: () => Math.max(1, Math.abs(part() - zero) * w), height: 4, rx: 2, ...accent }),
      mark && [
        ui.line({ key: key + '-mark', x1: mx, y1: ty - 9, x2: mx, y2: ty + 9, stroke: '@warning', strokeWidth: 2, inert: true }),
        text(key + '-mark-label', () => mx() + 6, ty + 14, 'Tc 2.269', { fontSize: 11, fill: '@warning' }),
      ],
      ui.circle({ key: key + '-thumb', cx: () => x + part() * w, cy: ty, r: 7, fill: '@surface', stroke: '@accent', strokeWidth: 3, drag: drag((max - min) / w) }),
    ];
  };
  const x = 804, w = 764, tile = (i, label, value, note, { unit, color = '@ink' } = {}) => {
    const cw = (w - 48) / 4, left = x + 24 + i * cw, tx = left + (i ? 18 : 0), y = 388;
    return [
      i ? ui.line({ key: 'div' + i, x1: left, y1: y - 8, x2: left, y2: y + 80, stroke: '@line', inert: true }) : null,
      text('tile-l' + i, tx, y, label, { fontSize: 11, fontWeight: 650 }), text('tile-v' + i, tx, y + 34, value, { fontSize: 30, fontWeight: 650, fill: color }),
      unit && text('tile-u' + i, () => tx + ui.measure(value(), { fontSize: 30, fontWeight: 650 }).width + 6, y + 39, unit, { fontSize: 14, fontWeight: 500 }), text('tile-s' + i, tx, y + 68, note),
    ];
  };
  const Tc = () => sim().Tc, cold = () => sim().now < Tc(), exact = (k, f) => () => sim()[k] === null ? 'no exact result with a field' : 'exact ' + f(sim()[k]), title = { fontSize: 26, fontWeight: 700 };
  return { scene: [
    text('title', 32, 42, 'Ising model', { ...title, fill: '@ink' }), text('title-2', 44 + ui.measure('Ising model', title).width, 42, 'Phase transition, live', { fontSize: 26 }),
    text('sub', 32, 74, '128 × 128 spins with periodic edges  ·  Metropolis updates, one sweep a frame  ·  dashed lines are Onsager\'s exact solution', { fontSize: 13 }),
    card('controls-card', [x, 100, w, 236]), text('controls-card-title', x + 24, 132, 'Temperature and field', { fontSize: 17, fontWeight: 650, fill: '@ink' }), text('controls-card-sub', x + 24, 154, 'Cool the lattice through Tc and it picks a direction for itself', { fontSize: 13 }),
    control([x + 24, 178, 346], { input: T, key: 'T', label: 'Temperature', digits: 2, unit: 'J/k', min: 1, max: 4, snap: () => [Tc()], mark: Tc }),
    control([x + 394, 178, 346], { input: h, key: 'h', label: 'Applied field', digits: 2, unit: 'J', min: -1, max: 1, snap: [0] }),
    card('readouts-card', [x, 356, w, 132]),
    tile(0, 'MAGNETISATION', () => minus(sim().m.toFixed(3)), exact('exactM', v => (v ? '±' : '') + v.toFixed(3))),
    tile(1, 'ENERGY PER SPIN', () => minus(sim().e.toFixed(3)), exact('exactE', v => minus(v.toFixed(3))), { unit: 'J' }),
    tile(2, 'T / Tc', () => (sim().now / Tc()).toFixed(3), () => cold() ? 'ordered phase' : 'disordered phase', { color: () => cold() ? '@accent' : '@warning' }),
    tile(3, 'SWEEPS', () => sim().sweep.toLocaleString('en-US'), () => (sim().sweep * 16384 / 1e6).toFixed(1) + ' M flips tried'),
  ] };
});
