defineModel(({ sim }, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 12, fill: '@muted', dominantBaseline: 'middle', ...o });
  const card = (key, x, title) => [
    ui.rect({ key, x: x + 0.5, y: 508.5, width: 371, height: 459, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    text(key + '-title', x + 24, 540, title, { fontSize: 17, fontWeight: 650, fill: '@ink' }),
  ];
  const x2 = 1196, last = () => Math.max(400, sim().sweep), across = at => ({ axis: 'y', at }), found = ui.derived(() => sim().scan ?? { Ts: [], C: [], chi: [] });
  // What a scan has measured so far, on an axis that grows with it.
  const response = (i, key, label, least, y) => {
    const ys = () => found()[key], top = () => { const v = Math.max(least, ...ys()) * 1.1, step = ui.niceStep(v, 4); return Math.ceil(v / step) * step; };
    const plot = ui.plot({ key, box: [x2 + 56, y, 292, 128], x: { domain: [1.5, 3.5], step: 0.5, labels: !!i, label: i ? 'temperature, J/k' : '' }, y: { domain: () => [0, top()], count: 4, label } });
    return [
      plot.grid, plot.reference(key + '-tc', 'x', () => sim().Tc, { stroke: '@warning' }), text(key + '-tc-label', () => plot.X(sim().Tc) + 6, y + 10, 'Tc', { fill: '@warning', fontWeight: 600 }),
      ui.when(() => ys().length > 1, () => plot.curve(key + '-line', () => found().Ts, ys, { stroke: '@spin-line' })),
      ui.each(ys, (_, j) => key + j, (v, name, j) => plot.point(name, () => found().Ts[j()], v, { r: 3.5, fill: '@surface', stroke: '@spin-line', strokeWidth: 2, inert: true })),
    ];
  };
  return {
    // The history is drawn in the document, from these.
    outputs: {
      from: () => last() - 400, last, floor: () => Math.floor(2 * Math.min(-2 - Math.abs(sim().h), ...sim().es)) / 2,   // room for the field's energy, and for older samples under another
      mag: () => sim().exactM === null ? [] : sim().exactM ? [across(sim().exactM), across(-sim().exactM)] : [across(0)], energy: () => sim().exactM === null ? [] : [across(sim().exactE)],
      xs: () => sim().xs, ms: () => sim().ms, es: () => sim().es.map(v => Math.min(0, v)),
    },
    scene: [
      card('history-card', 804, 'Last 400 sweeps'), card('scan-card', x2, 'Response against temperature'),
      ui.when(() => !sim().scan, () => text('scan-card-sub', x2 + 24, 562, 'Press Scan to measure the peaks at Tc', { fontSize: 13 })),
      response(0, 'C', 'Specific heat per spin, k', 2, 604), response(1, 'chi', 'Susceptibility per spin, 1/J', 20, 782),
    ],
  };
});
