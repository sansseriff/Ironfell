function niceStep(x) { const e = Math.pow(10, Math.floor(Math.log10(x))), f = x / e; return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10) * e; }

defineModel(({ th }, ui) => {
  const W = () => ui.size().width, H = () => ui.size().height;
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@ink-2', dominantBaseline: 'middle', ...o });
  const curve = ui.derived(() => th().curve), V = () => th().V, R = () => th().R, target = () => th().target;
  const note = () => {
    const { N, vTarget } = th(), pins = 'With ' + N + ' × ' + N + ' pins the ';
    return pins + (vTarget === null ? '0.8 K/W target is out of reach below 5 m/s' : vTarget <= 0.5 ? 'target is met across the whole range' : '0.8 K/W target needs at least ' + vTarget.toFixed(1) + ' m/s');
  };
  // Both axes have the same number of steps, so that one grid serves them.
  const axes = ui.derived(() => {
    const maxR = Math.max(...curve().R, target() * 1.15), step = niceStep(maxR / 4), yMax = Math.ceil(maxR * 1.04 / step) * step, n = Math.round(yMax / step);
    const stepP = niceStep(Math.max(...curve().dP) * 1.04 / n);
    return { step, yMax, stepP, pMax: stepP * n };
  });
  const x0 = 60, y0 = 108, x1 = () => W() - 60, y1 = () => H() - 46, plotW = () => x1() - x0;
  const plot = ui.plot({ key: 'air', box: () => [x0, y0, plotW(), y1() - y0], baseline: false,
    x: { domain: [0.5, 5], step: 0.5, grid: false, tickLength: 5, offset: 16, label: 'Fan airflow, m/s' },
    y: { domain: () => [0, axes().yMax], step: () => axes().step, format: v => { const s = axes().step; return v.toFixed(s < 0.1 ? 2 : s < 1 ? (s * 10 % 1 ? 2 : 1) : 0); } },
    right: { domain: () => [0, axes().pMax], step: () => axes().stepP, color: '@pressure', format: v => v.toFixed(axes().stepP < 1 ? 1 : 0) } });
  // The legend, each entry after the last.
  let x = 24;
  const legend = [['lr', 'Rθ, K/W (left)', '@resistance'], ['lp', 'ΔP, Pa (right)', '@pressure', '5 3'], ['lt', '0.8 K/W target', '@warning', '2 3'], ['ln', 'now (drag)', '@accent']].map(([key, label, stroke, dash]) => {
    const at = x;
    x += 24 + ui.measure(label, { fontSize: 12 }).width + 18;
    return [
      key === 'ln' ? ui.circle({ key: key + '-g', cx: at + 9, cy: 84, r: 5, fill: '@surface', stroke, strokeWidth: 2.5, inert: true })
        : ui.line({ key: key + '-g', x1: at, y1: 84, x2: at + 18, y2: 84, stroke, strokeWidth: 2.5, strokeDasharray: dash, inert: true }),
      text(key + '-t', at + 24, 84, label),
    ];
  });
  // The point now, which drags along the airflow, and its tag on the side that has room.
  const px = () => plot.X(V()), py = () => plot.Y(R()), tag = () => R().toFixed(2) + ' K/W at ' + V().toFixed(1) + ' m/s', bold = { fontSize: 12, fontWeight: 650 };
  const tagW = ui.derived(() => ui.measure(tag(), bold).width + 16), tagX = ui.derived(() => px() + 16 + tagW() > x1() ? px() - 16 - tagW() : px() + 16), tagY = ui.derived(() => py() - 34 < y0 ? py() + 14 : py() - 34);
  return { scene: [
    ui.rect({ key: 'card', x: 0.5, y: 0.5, width: () => W() - 1, height: () => H() - 1, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    text('h', 24, 34, 'Thermal resistance vs airflow', { fontSize: 17, fontWeight: 650, fill: '@ink' }),
    text('hs', 24, 56, note, { fontSize: 13, fill: '@muted' }),
    legend,
    ui.rect({ key: 'band', x: x0, y: y0, width: plotW, height: () => plot.Y(target()) - y0, fill: '@warning-soft', opacity: 0.55, inert: true }),
    plot.grid,
    plot.curve('dp', () => curve().V, () => curve().dP, { stroke: '@pressure', strokeWidth: 2, strokeDasharray: '5 3' }, true),
    plot.reference('target', 'y', target, { stroke: '@warning', strokeWidth: 2, strokeDasharray: '2 3' }),
    plot.curve('r', () => curve().V, () => curve().R, { stroke: '@resistance', strokeWidth: 3 }),
    ui.line({ key: 'cx', x1: px, y1: py, x2: px, y2: y1, stroke: '@accent', strokeDasharray: '3 3', inert: true }),
    ui.line({ key: 'cy', x1: x0, y1: py, x2: px, y2: py, stroke: '@accent', strokeDasharray: '3 3', inert: true }),
    ui.circle({ key: 'pt-halo', cx: px, cy: py, r: 13, fill: '@accent-soft', opacity: 0.9, inert: true }),
    plot.point('pt', V, R, { r: 8, fill: '@surface', stroke: '@accent', strokeWidth: 3, meta: { drags: 'airflow' },
      drag: { axis: 'x', drives: ui.input('airflow'), value: V, scale: () => 4.5 / plotW(), min: 0.5, max: 5, snap: [1, 2, 3, 4] } }),
    ui.rect({ key: 'tag-bg', x: tagX, y: tagY, width: tagW, height: 22, rx: 6, fill: '@surface', stroke: '@accent', inert: true }),
    text('tag', () => tagX() + 8, () => tagY() + 11.5, tag, { fontWeight: 650, fill: '@accent' }),
  ] };
});
