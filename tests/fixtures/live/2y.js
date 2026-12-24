defineModel(({ beam }, ui) => {
  const H = () => ui.size().height || 132, g = 16, cw = () => ((ui.size().width || 624) - 2 * g) / 3, warn = () => beam().SF < 1.5;
  const hanging = { dominantBaseline: 'hanging' }, big = { fontSize: 36, fontWeight: 650 };
  const card = (i, k, label, value, unit, sub, on = () => false) => {
    const x = () => i * (cw() + g), alert = (yes, no) => () => on() ? yes : no;
    return [
      ui.rect({ key: k + '-card', x, y: 0, width: cw, height: H, rx: 16, fill: alert('@warning-soft', '@panel'), stroke: alert('@warning', '@rule'), strokeWidth: alert(1.5, 1) }),
      ui.text({ key: k + '-l', x: () => x() + 20, y: 20, content: label, fontSize: 13, fontWeight: 600, fill: alert('@warning', '@muted'), ...hanging }),
      ui.text({ key: k + '-v', x: () => x() + 20, y: 44, content: value, ...big, fill: alert('@warning', '@ink'), ...hanging }),
      unit && ui.text({ key: k + '-u', x: () => x() + 26 + ui.measure(value(), big).width, y: 60, content: unit, fontSize: 15, fill: '@muted', ...hanging }),
      sub && ui.text({ key: k + '-s', x: () => x() + 20, y: () => H() - 20, content: sub, fontSize: 12, fill: '@muted' }),
    ];
  };
  // The safety factor's gauge, 0 to 4, with the least allowed marked.
  const x = () => 2 * (cw() + g) + 20, gw = () => cw() - 40, gy = () => H() - 34, least = () => x() + gw() * 1.5 / 4, note = { fontSize: 11, ...hanging };
  const badge = ui.measure('BELOW 1.5', { fontSize: 10, fontWeight: 700 }).width + 14, bx = () => 2 * (cw() + g) + cw() - 20 - badge;
  return { scene: [
    card(0, 'd', 'Tip deflection', () => beam().tipMM.toFixed(2), 'mm', () => 'δ/L = 1/' + Math.round(beam().L * 1000 / beam().tipMM)),
    card(1, 's', 'Max bending stress', () => beam().sigmaMax.toFixed(1), 'MPa', 'at the wall, x = 0'),
    card(2, 'f', 'Safety factor vs yield', () => beam().SF.toFixed(2), '', '', warn),
    ui.rect({ key: 'g-bg', x, y: gy, width: gw, height: 6, rx: 3, fill: () => warn() ? '@panel' : '@grid' }),
    ui.rect({ key: 'g-fg', x, y: gy, width: () => Math.max(6, gw() * (Math.min(beam().SF, 4) / 4)), height: 6, rx: 3, fill: () => warn() ? '@warning' : '@steel' }),
    ui.line({ key: 'g-t', x1: least, y1: () => gy() - 4, x2: least, y2: () => gy() + 10, stroke: '@ink', strokeWidth: 2 }),
    ui.text({ key: 'g-tl', x: least, y: () => gy() + 14, content: 'min 1.5', fill: '@ink-2', textAnchor: 'middle', ...note }),
    ui.text({ key: 'g-yl', x: () => x() + gw(), y: () => gy() + 14, content: 'fy 250 MPa', fill: '@muted', textAnchor: 'end', ...note }),
    ui.when(warn, () => [
      ui.rect({ key: 'badge', x: bx, y: 46, width: badge, height: 18, rx: 9, fill: '@warning' }),
      ui.text({ key: 'badge-t', x: () => bx() + badge / 2, y: 55.5, content: 'BELOW 1.5', fontSize: 10, fontWeight: 700, fill: '@panel', textAnchor: 'middle', dominantBaseline: 'middle' }),
    ]),
  ] };
});
