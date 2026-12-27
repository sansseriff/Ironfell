// The same layers can be composed in an annotated scene with ui.plot.
defineModel((i, ui) => {
  const ready = () => i.w() > 0 && i.h() > 0 && i.x()[1] > i.x()[0] && i.y()[1] > i.y()[0];
  const panel = ui.plot({
    key: 'plot',
    box: () => [0, 0, i.w(), i.h()],
    x: { domain: i.x, scale: i.sx, step: () => i.dx() || undefined, label: i.xlabel, labels: i.labels },
    y: { domain: i.y, scale: i.sy, step: () => i.dy() || undefined, label: i.ylabel, count: 4 },
  });
  return { scene: ui.when(ready, () => [
    panel.grid,
    ['x', 'y'].map(axis => ui.each(() => i.lines().map((l, n) => ({ ...l, n })).filter(l => l.axis === axis), l => l.n, (l, n) => panel.reference('reference' + n, axis, () => l().at))),
    ui.when(() => i.xs().length > 1 && i.ys().length === i.xs().length, () => panel.curve('samples', i.xs, i.ys, { stroke: '@curve' })),
  ]) };
});
