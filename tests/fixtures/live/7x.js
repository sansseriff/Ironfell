const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
function card(ui, s, key, [x, y, w, h], title, sub) {
  s.push(ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }));
  if (title) s.push(text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }));
  if (sub) s.push(text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }));
}

defineModel(({ rx, tr }, ui) => {
  const s = [], [x, y, w, h] = [32, 572, 350, 396], size = 264, x0 = x + (w - size) / 2, y0 = y + 76, mx = x0 + size / 2, my = y0 + size / 2;
  const d = ui.derived(() => {
    let far = tr().airy;
    for (const L of tr().spots) for (const p of L) far = Math.max(far, Math.hypot(p[0] - tr().cx, p[1] - tr().cy) * 1000);
    return ui.niceStep(far * 2.2, 4);
  });
  const k = () => size / 2 / (2 * d());
  card(ui, s, 'spot-card', [x, y, w, h], 'Spot on the detector', () => 'RMS circle and diffraction limit, grid ' + (d() < 1 ? d().toFixed(1) : d()) + ' µm');
  s.push(ui.rect({ key: 'frame', x: x0, y: y0, width: size, height: size, fill: '@surface', stroke: '@axis', inert: true }));
  const axis = { domain: () => [-2 * d(), 2 * d()], ticks: () => [-d(), 0, d()], zero: '@axis', labels: false };
  const spot = ui.plot({ key: 'spot', box: [x0, y0, size, size], x: axis, y: axis, baseline: false });
  s.push(...spot.grid);
  for (const li of [2, 0, 1]) s.push(ui.when(() => tr().spots[li].length, () => ui.points({ key: 'spots' + li, diameter: 3.6, color: () => rx().colors[li], opacity: 0.8, inert: true,
    xy: () => Float32Array.from(tr().spots[li].flatMap(p => [spot.X((p[0] - tr().cx) * 1000), spot.Y((p[1] - tr().cy) * 1000)])) })));
  s.push(ui.circle({ key: 'airy', cx: mx, cy: my, r: () => tr().airy * k(), fill: 'none', stroke: '@ink', strokeWidth: 1.5, strokeDasharray: '4 3', inert: true }));
  s.push(ui.circle({ key: 'rms', cx: mx, cy: my, r: () => Math.max(0.5, tr().rms * k()), fill: 'none', stroke: '@accent', strokeWidth: 2.5, inert: true }));
  ['F', 'd', 'C'].forEach((n, li) => { const tx = x + 46 + li * 92, ty = y + h - 28;
    s.push(ui.circle({ key: 'dot' + li, cx: tx, cy: ty, r: 5, fill: () => rx().colors[li], inert: true }), text(ui, 'each' + li, tx + 11, ty, () => n + '  ' + tr().each[li].toFixed(1) + ' µm', { fill: '@ink-2' })); });
  return { scene: s };
});
