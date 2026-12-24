const signed = v => (v < 0 ? '−' : v > 0 ? '+' : '') + Math.abs(v).toFixed(1);

defineModel(({ th }, ui) => {
  const W = () => ui.size().width, H = () => ui.size().height, left = i => 24 + i * (W() - 48) / 3, x = i => () => left(i) + (i ? 20 : 0);
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
  const meets = () => th().R <= th().target;
  const chip = () => { const d = Math.abs(th().R - th().target).toFixed(2); return (meets() ? '✓ ' + d + ' under' : '▲ ' + d + ' over') + ' 0.8 target'; };
  const tile = (i, key, label, value, unit, sub, note) => [
    i ? ui.line({ key: 'div' + i, x1: () => left(i), y1: 24, x2: () => left(i), y2: () => H() - 24, stroke: '@line', inert: true }) : null,
    text(key + '-l', x(i), 32, label, { fontSize: 11, fontWeight: 650 }),
    text(key + '-v', x(i), 72, value, { fontSize: 34, fontWeight: 650, fill: '@ink' }),
    text(key + '-u', () => x(i)() + ui.measure(value(), { fontSize: 34, fontWeight: 650 }).width + 6, 78, unit, { fontSize: 15, fontWeight: 500 }),
    sub ? text(key + '-s', x(i), 115, sub, { fontWeight: 600, fill: '@ink-2' }) : [
      ui.rect({ key: 'chip', x: x(i), y: 104, width: () => ui.measure(chip(), { fontSize: 12, fontWeight: 650 }).width + 18, height: 22, rx: 11, fill: () => meets() ? '@good-soft' : '@warning-soft', inert: true }),
      text('chip-t', () => x(i)() + 9, 115.5, chip, { fontWeight: 650, fill: () => meets() ? '@good' : '@warning' }),
    ],
    text(key + '-s2', x(i), 140, note),
  ];
  return { scene: [
    ui.rect({ key: 'card', x: 0.5, y: 0.5, width: () => W() - 1, height: () => H() - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    tile(0, 'tb', 'BASE TEMPERATURE', () => th().Tpeak.toFixed(1), '°C', () => signed(th().Tpeak - th().Ta) + ' K over 25 °C air', () => th().Q + ' W in, peak under source'),
    tile(1, 'r', 'THERMAL RESISTANCE', () => th().R.toFixed(2), 'K/W', null, () => 'conv ' + th().Rconv.toFixed(2) + ' + spread ' + (th().Rsp + th().R1d).toFixed(2)),
    tile(2, 'dp', 'PRESSURE DROP', () => th().dP.toFixed(th().dP < 100 ? 1 : 0), 'Pa', () => 'h ' + th().h.toFixed(0) + ' W/m²K · η fin ' + th().eta.toFixed(2), () => 'Re ' + th().Re.toFixed(0) + ' between pins'),
  ] };
});
