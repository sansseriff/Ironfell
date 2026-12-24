const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
const card = (ui, key, [x, y, w, h], title, sub) => [
  ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
  title && text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }),
  sub && text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }),
];
const X = 1112, Y = 672, W = 432, H = 238;
function ranges(curves) {
  const lx = [0.03,30], ly = [0.05,1000];
  for (const c of curves) for (const [loss,heat] of c) {
    lx[0]=Math.min(lx[0],loss/1.1); lx[1]=Math.max(lx[1],loss*1.8);
    ly[0]=Math.min(ly[0],heat/1.1); ly[1]=Math.max(ly[1],heat*1.5);
  }
  return {lx,ly};
}
function nearest(curves, [mx, my]) {
  const {lx,ly} = ranges(curves), lg = Math.log10;
  const px = v => X + W * (lg(v) - lg(lx[0])) / (lg(lx[1]) - lg(lx[0])), py = v => Y + H - H * (lg(v) - lg(ly[0])) / (lg(ly[1]) - lg(ly[0]));
  let best = null;
  curves.forEach((c, k) => { for (let i = 0; i + 1 < c.length; i++) {
    const a = [px(c[i][0]), py(c[i][1])], v = [px(c[i + 1][0]) - a[0], py(c[i + 1][1]) - a[1]];
    const u = Math.min(1, Math.max(0, ((mx - a[0]) * v[0] + (my - a[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]))), x = a[0] + u * v[0], y = a[1] + u * v[1], q = Math.hypot(mx - x, my - y);
    if (!best || q < best.q) best = { q, x, y, cable: k, L: c[i][2] * Math.pow(c[i + 1][2] / c[i][2], u) };
  } });
  return best;
}
defineModel(({ d, L, cable }, ui) => {
  const held = ui.state(null);
  const on = () => held()?.cable ?? cable();
  const range = ui.derived(() => ranges(d().curves));
  const plot = ui.plot({ key: 'trade', box: [X, Y, W, H],
    x: { domain: () => range().lx, scale: 'log', label: () => 'signal lost at ' + d().f.toFixed(1) + ' GHz, dB' },
    y: { domain: () => range().ly, scale: 'log' } });
  const at = { x: () => held()?.x ?? plot.X(d().loss), y: () => held()?.y ?? plot.Y(d().heat) };
  return {
    actions: { slide({ current, phase }) {
      if (phase === 'cancel') return held.set(null);
      const n = nearest(d().curves, current);
      held.set(phase === 'end' ? null : n);
      if (phase === 'end') return { set: { L: Math.round(n.L * 2) / 2, cable: n.cable } };
    } },
    scene: [
      card(ui, 'tradeoff-card', [1052, 588, 516, 380], 'Longer is colder, but quieter', 'Drag the dot along a line for length, across for metal'),
      plot.grid, text(ui, 'yl', X + W, Y + 12, 'mW into the cold stage', { textAnchor: 'end' }),
      ui.each(() => d().curves, (c, k) => k, (c, key) => {
        const k = +key, mine = () => k === on(), first = () => c()[0], last = () => c()[c().length - 1];
        return [
          plot.curve('curve' + k, () => c().map(q => q[0]), () => c().map(q => q[1]), { stroke: () => mine() ? '@ink' : '@muted', strokeWidth: () => mine() ? 3 : 2 }),
          text(ui, 'name' + k, () => plot.X(first()[0]) + 10, () => plot.Y(first()[1]) - 9, (k ? 'Copper' : 'Brass') + ', 4 in', { fontSize: 13, fontWeight: () => mine() ? 650 : 400, fill: () => mine() ? '@ink' : '@muted' }),
          text(ui, 'end' + k, () => plot.X(last()[0]) + 8, () => plot.Y(last()[1]) + 2, '40 in', {}),
        ];
      }),
      plot.point('dot', () => d().loss, () => d().heat, { cx: at.x, cy: at.y, r: 9, fill: '@surface', stroke: '@accent', strokeWidth: 3.5, drag: { action: 'slide' } }),
      text(ui, 'dot-label', () => at.x() - 14, () => at.y() + 17, () => (held()?.L ?? L()).toFixed(1) + ' in', { fontSize: 13, fontWeight: 650, fill: '@accent', textAnchor: 'end' }),
    ],
  };
});
