defineModel((_, ui) => {
  const text = (key, y, content, o) => ui.text({ key, x: 846, y, content, fontSize: 13, fill: '@muted', dominantBaseline: 'middle', ...o });
  return { scene: [
    ui.rect({ key: 'view-card', x: 822.5, y: 572.5, width: 395, height: 395, rx: 16, fill: '@surface', stroke: '@line', strokeWidth: 1, inert: true }),
    text('view-card-title', 604, 'The same rays in 3D', { fontSize: 17, fontWeight: 650, fill: '@ink' }), text('view-card-sub', 626, 'Drag to orbit, then scroll to zoom'),
  ] };
});
