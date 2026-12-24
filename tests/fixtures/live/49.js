const SANS = 'Inter, "SF Pro Text", system-ui, sans-serif';
const fix3 = v => { const a = Math.abs(v); return a >= 100 ? v.toFixed(0) : a >= 10 ? v.toFixed(1) : v.toFixed(2); };
const fmtHz = f => f >= 999.5 ? fix3(f / 1000) + ' kHz' : fix3(f) + ' Hz', minus = s => s.replace(/^-/, '−');

defineModel(({ d, L }, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 11.5, fill: '@muted', fontFamily: SANS, dominantBaseline: 'middle', inert: true, ...o });
  const circle = o => ui.circle({ fill: '@surface', inert: true, ...o }), frame = (key, box) => ui.rect({ key, x: () => box()[0], y: () => box()[1], width: () => box()[2], height: () => box()[3], fill: 'none', stroke: '@rule-strong', strokeWidth: 1, inert: true });
  const magBox = () => L().mag, phaseBox = () => L().phase;
  const frequency = { domain: [10, 1e5], scale: 'log', minor: '@rule', grid: '@rule-strong', fontSize: 11.5, offset: 18, edge: true, format: f => f >= 1000 ? f / 1000 + ' kHz' : f + ' Hz' };
  const mag = ui.plot({ key: 'mag', box: magBox, x: { ...frequency, labels: false }, baseline: false, y: { domain: [-70, 10], step: 10, grid: '@rule', zero: '@rule-strong', fontSize: 11.5, offset: 10, format: v => v > 0 ? '+' + v : minus(String(v)) } });
  const phase = ui.plot({ key: 'phase', box: phaseBox, x: frequency, baseline: false, y: { domain: [-180, 0], step: 45, grid: '@rule', zero: '@rule', fontSize: 11.5, offset: 10, format: v => minus(String(v)) + '°' } });
  // What a drag moves: the curves only when a part changed.
  const db = ui.derived(() => d().mag), ph = ui.derived(() => d().ph), f3 = ui.derived(() => d().f3);
  const count = ui.derived(() => db().length), fs = ui.derived(() => Array.from({ length: count() }, (_, i) => Math.pow(10, 1 + 4 * i / (count() - 1))));
  const x3 = ui.derived(() => mag.X(f3())), y3 = () => mag.Y(-3), ph3 = ui.derived(() => { const x = f3() / d().f0b; return -Math.atan2(x / d().Qb, 1 - x * x) * 180 / Math.PI; });
  // The -3 dB label keeps clear of the f0 handle's line and of the frame.
  const label = () => '−3 dB · ' + fmtHz(f3()), lw = ui.derived(() => ui.measure(label(), { fontSize: 12, fontWeight: 650 }).width + 16);
  const at = ui.derived(() => {
    const xf0 = mag.X(d().fc), w = lw(), near = x => xf0 > x - 6 && xf0 < x + w + 6;
    let x = x3() + 10, y = y3() - 26;
    if (near(x)) { x = Math.min(x3() - 10, xf0 - 12) - w; y = y3() + 8; }
    if (x + w > magBox()[0] + magBox()[2] - 4) { x = x3() - 10 - w; y = y3() + 8; if (near(x)) x = xf0 - 12 - w; }
    return [x, y];
  });
  const peakDb = () => d().peakDb, loud = () => peakDb() > 3, xp = () => mag.X(d().peakF), yp = () => mag.Y(peakDb());
  const legend = [['@series-mag', 'Magnitude'], ['@series-phase', 'Phase'], ['@series-mag', '−3 dB point', true], ['@accent', 'f₀ handle']];
  return { scene: [
    mag.grid, phase.grid, phase.reference('mid', 'y', -90, { stroke: '@rule-strong', strokeDasharray: '', strokeWidth: 1, inert: true }),
    text('ydb', () => magBox()[0] - 10, () => magBox()[1] - 16, 'dB', { fontWeight: 600, textAnchor: 'end' }), frame('frame-m', magBox), frame('frame-p', phaseBox),
    mag.reference('ref3', 'y', -3, { stroke: '@muted', strokeWidth: 1, strokeDasharray: '2 4', opacity: 0.7, inert: true }),
    mag.curve('curve-mag', fs, db, { stroke: '@series-mag' }), phase.curve('curve-ph', fs, ph, { stroke: '@series-phase' }),
    ui.line({ key: 'drop3', x1: x3, y1: y3, x2: x3, y2: () => phaseBox()[1] + phaseBox()[3], stroke: '@ink-2', strokeWidth: 1, strokeDasharray: '3 3', inert: true }),
    circle({ key: 'pt3', cx: x3, cy: y3, r: 5, stroke: '@series-mag', strokeWidth: 2.25 }), circle({ key: 'pt3p', cx: x3, cy: () => phase.Y(ph3()), r: 4, stroke: '@series-phase', strokeWidth: 2 }),
    ui.rect({ key: 'lab3-bg', x: () => at()[0], y: () => at()[1], width: lw, height: 20, rx: 6, fill: '@surface', stroke: '@series-mag', strokeWidth: 1, inert: true }),
    text('lab3', () => at()[0] + 8, () => at()[1] + 10, label, { fontSize: 12, fontWeight: 650, fill: '@ink' }),
    text('labp3', () => x3() + 8, () => phase.Y(ph3()) - 12, () => minus(ph3().toFixed(0)) + '°', { fontWeight: 600, fill: '@series-phase' }),
    ui.when(() => peakDb() > 0.05 && d().peakF, () => [
      circle({ key: 'pk', cx: xp, cy: yp, r: 3.5, fill: () => loud() ? '@warning' : '@series-mag' }),
      text('pk-l', () => xp() - 9, () => yp() - 10, () => 'peak ' + minus((peakDb() > 0.005 ? '+' : '') + peakDb().toFixed(2) + ' dB'), { fontWeight: 650, fill: () => loud() ? '@warning' : '@ink-2', textAnchor: 'end' }),
    ]),
    // The legend, from the card's right edge back.
    ui.items(() => {
      const [bx, by, bw] = L().cards.bode, out = [], y = by + 28;
      let x = bx + bw - 20;
      for (let i = legend.length - 1; i >= 0; i--) {
        const [stroke, label, ring] = legend[i];
        x -= ui.measure(label, { fontSize: 12 }).width;
        out.push(text('lg-t' + i, x, y, label, { fontSize: 12, fill: '@ink-2' }));
        x -= 24;
        out.push(ring ? circle({ key: 'lg-s' + i, cx: x + 9, cy: y, r: 4.5, stroke, strokeWidth: 2 }) : ui.line({ key: 'lg-s' + i, x1: x, y1: y, x2: x + 18, y2: y, stroke, strokeWidth: 2.5, inert: true }));
        x -= 18;
      }
      return out;
    }),
  ] };
});
