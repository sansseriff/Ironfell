const signed = (v, d) => (v < 0 ? '−' : v > 0 ? '+' : '') + Math.abs(v).toFixed(d);
const ORIGIN = [32, 100];   // this card's position on the page (rasters are placed in page px)
const BAR = { x: 24, w: 380 };
/** The colour bar's labels: both ends, and round numbers with room between. */
function marksOf({ lo, hi }) {
  const span = hi - lo, step = span <= 8 ? 1 : span <= 16 ? 2 : span <= 40 ? 5 : 10, marks = [lo];
  for (let t = Math.ceil(lo / step) * step; t <= hi + 1e-9; t += step) if ((t - lo) / span * BAR.w > 22 && (hi - t) / span * BAR.w > 22) marks.push(t);
  return [...marks, hi];
}

defineModel(({ th, cut }, ui) => {
  const W = () => ui.size().width, foot = () => ui.size().height - 92, bar = () => foot() + 38;
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@ink-2', dominantBaseline: 'middle', ...o });
  const width = (content, o) => ui.measure(content, { fontSize: 12, ...o }).width;
  const heading = { fontWeight: 600 };
  // The peak, in a chip at the top right.
  const chip = () => 'Peak ' + th().Tpeak.toFixed(1) + ' °C under the source', chipW = ui.derived(() => width(chip(), heading) + 34), chipX = () => W() - 24 - chipW();
  // The footer: the colour bar, the air between it and the cut plane's key, which ends at the right.
  const out = () => 'out ' + th().Tout.toFixed(1) + ' °C';
  const cutX = () => W() - 24 - 22 - width('ghosted part removed'), airX = ui.derived(() => Math.round((BAR.x + BAR.w + cutX()) / 2 - (152 + width(out())) / 2));
  const scale = ui.derived(() => th().scale), at = t => BAR.x + (t - scale().lo) / (scale().hi - scale().lo) * BAR.w;
  const arrow = (key, dx, color) => {
    const x = () => airX() + dx, y = () => bar() + 6;
    return [
      ui.line({ key: key + 's', x1: x, y1: y, x2: () => x() + 22, y2: y, stroke: color, strokeWidth: 3, inert: true }),
      ui.polyline({ key: key + 'h', points: () => [[x() + 20, y() - 6], [x() + 30, y()], [x() + 20, y() + 6]], closed: true, fill: color, stroke: color, inert: true }),
    ];
  };
  return { scene: [
    ui.rect({ key: 'card', x: 0.5, y: 0.5, width: () => W() - 1, height: () => ui.size().height - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    text('h', 24, 34, 'Temperature field', { fontSize: 17, fontWeight: 650, fill: '@ink' }),
    text('hs', 24, 56, () => 'Cut-away at x = ' + signed(Math.max(-30, Math.min(28, cut())), 0) + ' mm from the centre, across the flow. Drag the blue ball to slide the cut; drag empty space to orbit.', { fontSize: 13, fill: '@muted' }),
    ui.rect({ key: 'peak-bg', x: chipX, y: 22, width: chipW, height: 26, rx: 13, fill: '@surface-2', stroke: '@line', inert: true }),
    ui.circle({ key: 'peak-dot', cx: () => chipX() + 12, cy: 35, r: 4, fill: '@heat-5', inert: true }),
    text('peak', () => chipX() + 22, 35, chip, heading),
    ui.line({ key: 'fdiv', x1: 24, y1: foot, x2: () => W() - 24, y2: foot, stroke: '@line', inert: true }),
    text('cb-t', BAR.x, () => foot() + 22, 'Surface temperature, °C', heading),
    ui.raster({ key: 'cb', x: BAR.x + ORIGIN[0], y: () => bar() + ORIGIN[1], width: BAR.w, height: 12, cols: 120, rows: 1, values: Array.from({ length: 120 }, (_, i) => i / 119),
      palette: ['@heat-1', '@heat-2', '@heat-3', '@heat-4', '@heat-5'], lo: 0, hi: 1 }),
    ui.rect({ key: 'cb-o', x: BAR.x, y: bar, width: BAR.w, height: 12, rx: 2, stroke: '@line', fill: 'none', inert: true }),
    ui.each(() => marksOf(scale()), t => t, (t, key) => [
      ui.line({ key: 'cbt' + key, x1: () => at(t()), y1: () => bar() + 12, x2: () => at(t()), y2: () => bar() + 17, stroke: '@axis', inert: true }),
      text('cbl' + key, () => at(t()), () => bar() + 28, () => String(t()), { fontSize: 11, fill: '@muted', textAnchor: 'middle' }),
    ]),
    text('air-t', airX, () => foot() + 22, () => 'Airflow, ' + th().V.toFixed(1) + ' m/s', heading),
    arrow('ain', 0, '@inlet'), text('ain-t', () => airX() + 40, () => bar() + 6, () => 'in ' + th().Ta.toFixed(0) + ' °C'),
    arrow('aout', 112, '@series-4'), text('aout-t', () => airX() + 152, () => bar() + 6, out),
    text('hk-t', cutX, () => foot() + 22, 'Cut plane', heading),
    ui.circle({ key: 'hk-dot', cx: () => cutX() + 7, cy: () => bar() + 6, r: 7, fill: '@accent', inert: true }),
    text('hk-l', () => cutX() + 22, () => bar() + 6, 'ghosted part removed'),
  ] };
});
