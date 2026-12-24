defineModel((_, ui) => {
  const text = (key, x, y, content, o) => ui.text({ key, x, y, content, fontSize: 13, fill: '@muted', dominantBaseline: 'middle', ...o });
  const title = { fontSize: 26, fontWeight: 700, fill: '@ink' }, cue = 'drag anything outlined in blue', pill = 62;
  // The key for the drag cue, laid out from the right.
  const words = () => ui.size().width - 32 - ui.measure(cue, { fontSize: 13 }).width, thumb = () => words() - 26, end = () => thumb() - 22;
  return { scene: [
    text('title', 32, 42, 'Pin-fin heatsink', title),
    text('title2', 32 + ui.measure('Pin-fin heatsink', title).width + 12, 42, 'Thermal explorer', { fontSize: 26, fontWeight: 400 }),
    text('sub', 32, 74, '60 × 60 × 5 mm aluminium 6063 base  ·  Ø3 × 25 mm pins, in-line grid  ·  40 W from a 20 × 20 mm source  ·  25 °C ducted inlet air'),
    text('cue-t', words, 42, cue, { fill: '@ink-2' }),
    ui.circle({ key: 'cue-thumb', cx: thumb, cy: 42, r: 7, fill: '@surface', stroke: '@accent', strokeWidth: 3, inert: true }),
    ui.rect({ key: 'cue-pill', x: () => end() - pill, y: 29, width: pill, height: 26, rx: 8, fill: '@accent-soft', stroke: '@accent', strokeWidth: 1.5, inert: true }),
    text('cue-pv', () => end() - pill / 2, 42, '‹ 2.0 ›', { fontWeight: 650, fill: '@accent', textAnchor: 'middle' }),
  ] };
});
