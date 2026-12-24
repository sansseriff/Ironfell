const signed = v => (v < 0 ? '−' : v > 0 ? '+' : '') + Math.abs(v).toFixed(0);
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v)), pinCounts = [4, 5, 6, 7, 8, 9, 10, 11, 12];
const PILL = { w: 164, h: 42 };

defineModel(({ airflow, pins, cut }, ui) => {
  const W = () => ui.size().width, text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
  const N = () => Math.round(clamp(pins(), 4, 12));
  // A label, a value to drag sideways, and its slider.
  const control = (i, { input, key, label, desc, min, max, show, unit, pxPer, snap, ticks = [] }) => {
    const y = 80 + i * 70, ty = y + 56, mid = y + PILL.h / 2, px = () => W() - 24 - PILL.w, track = () => W() - 48;
    const value = () => clamp(input(), min, max), part = () => (value() - min) / (max - min);
    const drag = scale => ({ axis: 'x', drives: ui.input(key), value, scale, min, max, snap });
    const vw = ui.derived(() => ui.measure(show(), { fontSize: 22, fontWeight: 700 }).width), uw = ui.measure(unit, { fontSize: 12 }).width, vx = () => px() + PILL.w / 2 - (vw() + 6 + uw) / 2;
    return [
      text(key + '-l', 24, y + 12, label, { fontSize: 15, fontWeight: 600, fill: '@ink' }),
      text(key + '-d', 24, y + 32, desc),
      ui.rect({ key: key + '-pill', x: px, y, width: PILL.w, height: PILL.h, rx: 10, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, meta: { drags: key }, drag: drag(1 / pxPer) }),
      text(key + '-cl', () => px() + 14, mid, '‹', { fontSize: 20, fill: '@accent', textAnchor: 'middle', inert: true }),
      text(key + '-cr', () => px() + PILL.w - 14, mid, '›', { fontSize: 20, fill: '@accent', textAnchor: 'middle', inert: true }),
      text(key + '-v', vx, mid + 1, show, { fontSize: 22, fontWeight: 700, fill: '@accent', inert: true }),
      text(key + '-u', () => vx() + vw() + 6, mid + 3, unit, { fontWeight: 600, fill: '@accent', inert: true }),
      ui.rect({ key: key + '-trk', x: 24, y: ty - 2, width: track, height: 4, rx: 2, fill: '@grid', inert: true }),
      ticks.map(t => { const x = () => 24 + (t - min) / (max - min) * track(); return ui.line({ key: key + '-tk' + t, x1: x, y1: ty + 5, x2: x, y2: ty + 9, stroke: '@axis', inert: true }); }),
      ui.rect({ key: key + '-fill', x: 24, y: ty - 2, width: () => Math.max(4, part() * track()), height: 4, rx: 2, fill: '@accent', inert: true }),
      ui.circle({ key: key + '-thumb', cx: () => 24 + part() * track(), cy: ty, r: 8, fill: '@surface', stroke: '@accent', strokeWidth: 3, meta: { drags: key }, drag: drag(() => (max - min) / track()) }),
    ];
  };
  return { scene: [
    ui.rect({ key: 'card', x: 0.5, y: 0.5, width: () => W() - 1, height: () => ui.size().height - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    text('h', 24, 34, 'Operating point', { fontSize: 17, fontWeight: 650, fill: '@ink' }),
    text('hs', 24, 56, 'Drag a value sideways, or its slider', { fontSize: 13 }),
    control(0, { input: airflow, key: 'airflow', label: 'Fan airflow', desc: 'Approach velocity at the fin face · 0.5–5 m/s', min: 0.5, max: 5, show: () => clamp(airflow(), 0.5, 5).toFixed(1), unit: 'm/s', pxPer: 72, snap: [1, 2, 3, 4] }),
    control(1, { input: pins, key: 'pins', label: 'Pins per side', desc: () => N() + ' × ' + N() + ' = ' + N() * N() + ' pins · ' + (60 / N()).toFixed(1) + ' mm pitch · 4–12', min: 4, max: 12, show: () => String(N()), unit: 'per side', pxPer: 18, snap: pinCounts, ticks: pinCounts }),
    control(2, { input: cut, key: 'cut', label: 'Cut plane', desc: 'Slice position along the flow · −30 to +28 mm', min: -30, max: 28, show: () => signed(Math.round(clamp(cut(), -30, 28))), unit: 'mm', pxPer: 4, snap: [0] }),
  ] };
});
