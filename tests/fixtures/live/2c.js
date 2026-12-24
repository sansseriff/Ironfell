const triangle = (x, y, way, r = 6, d = 8) => `M ${x} ${y - r} L ${x + way * d} ${y} L ${x} ${y + r} Z`;

defineModel(({ P, a }, ui) => {
  // Laid out from the right: a's pill, P's, then the cue that says they drag.
  const xA = () => (ui.size().width || 560) - 150, xP = () => xA() - 174, cue = () => xP() - 170, y = 24, h = 38;
  const caption = (key, x, content) => ui.text({ key, x: () => x() + 4, y: 4, content, fontSize: 11, fontWeight: 650, fill: '@muted', dominantBaseline: 'hanging' });
  const pill = (key, x, content, drag) => {
    const w = ui.derived(() => Math.max(150, ui.measure(content(), { fontSize: 18, fontWeight: 650 }).width + 64)), mid = y + h / 2;
    return [
      ui.rect({ key: key + '-pill', x, y, width: w, height: h, rx: 19, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, drag: { axis: 'x', drives: ui.input(key), ...drag } }),
      ui.path({ key: key + '-l', d: () => triangle(x() + 22, mid, -1), fill: '@accent', inert: true }),
      ui.path({ key: key + '-r', d: () => triangle(x() + w() - 22, mid, 1), fill: '@accent', inert: true }),
      ui.text({ key: key + '-v', x: () => x() + w() / 2, y: mid + 1, content, fontSize: 18, fontWeight: 650, fill: '@accent', textAnchor: 'middle', dominantBaseline: 'middle', inert: true }),
    ];
  };
  return { scene: [
    caption('lp', xP, 'LOAD  P   0.5 – 10 kN'), caption('la', xA, 'POSITION  a   0.2 – 2 m'),
    pill('P', xP, () => (+P()).toFixed(1) + ' kN', { value: () => +P(), scale: 0.02, min: 0.5, max: 10, snap: [1, 2, 4, 5, 6, 8, 10] }),
    pill('a', xA, () => (+a()).toFixed(2) + ' m', { value: () => +a(), scale: 0.005, min: 0.2, max: 2.0, snap: [0.5, 1, 1.5, 2] }),
    ui.rect({ key: 'cue-pill', x: cue, y: 31, width: 30, height: 24, rx: 12, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5 }),
    ui.path({ key: 'cue-l', d: () => triangle(cue() + 12, 43, -1, 6, 6), fill: '@accent' }),
    ui.path({ key: 'cue-r', d: () => triangle(cue() + 18, 43, 1, 6, 6), fill: '@accent' }),
    ui.text({ key: 'cue-t', x: () => cue() + 38, y: 43, content: 'drag to change', fontSize: 12, fill: '@muted', dominantBaseline: 'middle' }),
  ] };
});
