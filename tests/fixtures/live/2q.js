defineModel(({ beam }, ui) => {
  const bw = 480, by = 52, bh = 14, n = 6, cw = bw / n, kx = 580;
  const hanging = { dominantBaseline: 'hanging' };
  // Where the greatest stress is among the bands, which are drawn equally wide.
  const s = () => beam().sigmaMax, warn = () => s() >= beam().bands[4];
  const mx = ui.derived(() => {
    const bands = beam().bands;
    let i = 0; for (let k = 1; k < bands.length; k++) if (s() >= bands[k]) i = k;
    return (i + Math.min(1, (s() - bands[i]) / ((i < 5 ? bands[i + 1] : 350) - bands[i]))) * cw;
  });
  const key = (k, y, content) => ui.text({ key: k, x: kx + 36, y, content, fontSize: 12, fill: '@ink-2', dominantBaseline: 'middle' });
  const stroke = (k, x1, y1, x2, y2) => ui.line({ key: k, x1: kx + x1, y1, x2: kx + x2, y2, stroke: '@ink', strokeWidth: 1.5 });
  return { scene: [
    ui.text({ key: 'lt', x: 0, y: 4, content: 'Bending stress |σ| at the outer fibre (MPa)', fontSize: 13, fontWeight: 650, fill: '@ink', ...hanging }),
    Array.from({ length: n }, (_, i) => ui.rect({ key: 'b' + i, x: i * cw, y: by, width: cw, height: bh, fill: '@stress-' + (i + 1) })),
    ['0', '30', '60', '100', '167', '250'].map((t, i) => [
      ui.line({ key: 'tk' + i, x1: i * cw, y1: by + bh, x2: i * cw, y2: by + bh + 4, stroke: '@axis' }),
      ui.text({ key: 'tl' + i, x: i * cw, y: by + bh + 7, content: t, fontSize: 11, fill: i >= 4 ? '@warning' : '@muted', textAnchor: i === 0 ? 'start' : 'middle', fontWeight: i >= 4 ? 650 : 400, ...hanging }),
    ]),
    ui.text({ key: 'tl6', x: bw, y: by + bh + 7, content: 'yield +', fontSize: 11, fill: '@warning', fontWeight: 650, textAnchor: 'end', ...hanging }),
    ui.path({ key: 'mk', d: () => `M ${mx() - 6} ${by - 9} L ${mx() + 6} ${by - 9} L ${mx()} ${by - 1} Z`, fill: '@ink' }),
    ui.text({ key: 'mkt', x: () => Math.min(Math.max(mx(), 30), bw - 30), y: by - 12, content: () => 'max ' + s().toFixed(1), fontSize: 11, fontWeight: 650, fill: () => warn() ? '@warning' : '@ink', textAnchor: 'middle' }),
    ui.rect({ key: 'ks1', x: kx, y: 18, width: 24, height: 12, fill: 'none', stroke: '@steel', strokeWidth: 1.5 }), key('kt1', 24, 'Undeformed position'),
    ui.line({ key: 'ks2', x1: kx + 12, y1: 42, x2: kx + 12, y2: 52, stroke: '@accent', strokeWidth: 3 }),
    ui.path({ key: 'ks3', d: `M ${kx + 6} 51 L ${kx + 18} 51 L ${kx + 12} 59 Z`, fill: '@accent' }), key('kt2', 50, 'Load P (drag it)'),
    stroke('ks4', 12, 70, 12, 82), stroke('ks5', 6, 70, 18, 70), stroke('ks6', 6, 82, 18, 82), key('kt3', 76, 'Tip deflection (drawn ×20)'),
  ] };
});
