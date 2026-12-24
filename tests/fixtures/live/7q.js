const text = (ui, key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
function card(ui, s, key, [x, y, w, h], title, sub) {
  s.push(ui.rect({ key, x: x + 0.5, y: y + 0.5, width: w - 1, height: h - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }));
  if (title) s.push(text(ui, key + '-title', x + 24, y + 32, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }));
  if (sub) s.push(text(ui, key + '-sub', x + 24, y + 54, sub, { fontSize: 13 }));
}
// A label, a value to drag sideways, and a slider under both.
function control(ui, s, [x, y, w], o) {
  const { key, label, show, unit, value, min, max, snap, mark } = o, pw = 116, ph = 30, px = x + w - pw, ty = y + 42;
  const v = Math.min(max, Math.max(min, value)), f = (v - min) / (max - min);
  const drag = scale => ({ axis: 'x', drives: ui.input(key), value: v, scale, min, max, snap });
  s.push(text(ui, key + '-label', x, y + 15, label, { fontSize: 14, fontWeight: 600, fill: '@ink' }));
  s.push(ui.rect({ key: key + '-pill', x: px, y, width: pw, height: ph, rx: 9, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, drag: drag((max - min) / 400) }));
  for (const [k, c, a] of [['l', '‹', 12], ['r', '›', pw - 12]]) s.push(text(ui, key + '-' + k, px + a, y + ph / 2, c, { fontSize: 16, fill: '@accent', textAnchor: 'middle', inert: true }));
  const vw = ui.measure(show, { fontSize: 16, fontWeight: 700 }).width, uw = unit ? ui.measure(unit, { fontSize: 11, fontWeight: 600 }).width + 4 : 0, vx = px + (pw - vw - uw) / 2;
  s.push(text(ui, key + '-value', vx, y + ph / 2 + 0.5, show, { fontSize: 16, fontWeight: 700, fill: '@accent', inert: true }));
  if (unit) s.push(text(ui, key + '-unit', vx + vw + 4, y + ph / 2 + 1.5, unit, { fontSize: 11, fontWeight: 600, fill: '@accent', inert: true }));
  s.push(ui.rect({ key: key + '-track', x, y: ty - 2, width: w, height: 4, rx: 2, fill: '@grid', inert: true }));
  const zero = min < 0 ? -min / (max - min) : 0;
  s.push(ui.rect({ key: key + '-fill', x: x + Math.min(f, zero) * w, y: ty - 2, width: Math.max(1, Math.abs(f - zero) * w), height: 4, rx: 2, fill: '@accent', inert: true }));
  if (mark) {
    const mx = x + (mark.at - min) / (max - min) * w;
    s.push(ui.line({ key: key + '-mark', x1: mx, y1: ty - 9, x2: mx, y2: ty + 9, stroke: '@warning', strokeWidth: 2, inert: true }));
    s.push(text(ui, key + '-mark-label', mx + 6, ty + 14, mark.label, { fontSize: 11, fill: '@warning' }));
  }
  s.push(ui.circle({ key: key + '-thumb', cx: x + f * w, cy: ty, r: 7, fill: '@surface', stroke: '@accent', strokeWidth: 3, drag: drag((max - min) / w) }));
}
const minus = t => String(t).replace('-', '\u2212');
function tiles(ui, s, [x, y, w], list) {
  const cw = w / list.length;
  list.forEach((t, i) => {
    const tx = x + i * cw + (i ? 18 : 0);
    if (i) s.push(ui.line({ key: 'div' + i, x1: x + i * cw, y1: y - 8, x2: x + i * cw, y2: y + 80, stroke: '@line', inert: true }));
    s.push(text(ui, 'tile-l' + i, tx, y, t.label, { fontSize: 11, fontWeight: 650 }));
    const size = t.size || 30, vw = ui.measure(t.value, { fontSize: size, fontWeight: 650 }).width;
    s.push(text(ui, 'tile-v' + i, tx, y + 34, t.value, { fontSize: size, fontWeight: 650, fill: t.color || '@ink' }));
    if (t.unit) s.push(text(ui, 'tile-u' + i, tx + vw + 6, y + 39, t.unit, { fontSize: 14, fontWeight: 500 }));
    s.push(text(ui, 'tile-s' + i, tx, y + 68, t.note, {}));
  });
}

defineModel(({ D, field, rx, tr }, ui) => {
  const s = [], x = 1238, w = 330;
  // Built together, since the texts in one are placed after each other; only what differs is drawn anew.
  const together = build => s.push(ui.items(() => { const l = []; build(l); return l; }));
  // On the bench's title row.
  together(l => tiles(ui, l, [1000, 132, 544], [
    { label: 'RMS SPOT', value: tr().rms.toFixed(1), unit: 'µm', size: 26, note: 'diffraction ' + tr().airy.toFixed(1) + ' µm', color: tr().rms < 2 * tr().airy ? '@good' : '@ink' },
    { label: 'FOCAL LENGTH', value: rx().efl.toFixed(1), unit: 'mm', size: 26, note: 'f/' + tr().fno.toFixed(1) },
    { label: 'BEST FOCUS', value: tr().zBest.toFixed(2), unit: 'mm', size: 26, note: Math.abs(tr().zBest - rx().detZ) < 0.01 ? 'detector is there' : 'detector is ' + Math.abs(rx().detZ - tr().zBest).toFixed(2) + ' mm off' },
  ]));
  card(ui, s, 'controls-card', [x, 572, w, 396], 'Light', () => tr().lost ? tr().lost + ' of ' + tr().total + ' rays miss the lens' : 'Every ray gets through');
  together(l => control(ui, l, [x + 24, 654, w - 48], { key: 'D', label: 'Beam diameter', show: D().toFixed(1), unit: 'mm', value: D(), min: 4, max: 25, snap: [8, 16, 20] }));
  together(l => control(ui, l, [x + 24, 732, w - 48], { key: 'field', label: 'Field angle', show: minus(field().toFixed(1)), unit: '°', value: field(), min: -5, max: 5, snap: [0] }));
  return { scene: s };
});
