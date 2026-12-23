// The same layers can be composed in an annotated scene with ui.plot.
function run(i, ui) {
  if (!(i.w > 0 && i.h > 0 && i.x[1] > i.x[0] && i.y[1] > i.y[0])) return { scene: [] };
  const panel = ui.plot({
    key: 'plot',
    box: [0, 0, i.w, i.h],
    x: { domain: i.x, scale: i.sx, step: i.dx || undefined, label: i.xlabel, labels: i.labels },
    y: { domain: i.y, scale: i.sy, step: i.dy || undefined, label: i.ylabel, count: 4 },
  });
  const scene = panel.grid;
  i.lines.forEach(({ axis, at }, n) => scene.push(panel.reference('reference' + n, axis, at)));
  if (i.xs.length > 1 && i.ys.length === i.xs.length)
    scene.push(panel.curve('samples', i.xs, i.ys, { stroke: '@curve' }));
  return { scene };
}
