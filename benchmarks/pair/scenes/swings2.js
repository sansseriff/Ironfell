defineModel(({ swing, time }, ui) => {
  const N = 18, hue = (i) => ['#2563eb', '#0891b2', '#16a34a', '#ca8a04', '#ea580c', '#dc2626'][Math.floor(i / 3)];
  return { scene: [
    ui.path({ key: 'wave', xy: () => Float32Array.from(swing().flatMap(([q], i) => [70 + i * 34, 215 - q * 220])), fill: 'none', stroke: '#94a3b8', strokeWidth: 1.5 }),
    Array.from({ length: N }, (_, i) => [ui.line({ key: 'rest' + i, x1: 70 + i * 34, y1: 215, x2: 70 + i * 34, y2: () => 215 - swing()[i][0] * 220, stroke: hue(i), strokeWidth: 2, opacity: 0.5 }), ui.circle({ key: 'bob' + i, cx: 70 + i * 34, cy: () => 215 - swing()[i][0] * 220, r: 8, fill: hue(i) })]),
    ui.circle({ key: 'ring', cx: 900, cy: 215, r: 160, fill: 'none', stroke: '#e2e8f0', strokeWidth: 1.5 }), ui.line({ key: 'q', x1: 730, y1: 215, x2: 1070, y2: 215, stroke: '#e2e8f0', strokeWidth: 1 }), ui.line({ key: 'p', x1: 900, y1: 45, x2: 900, y2: 385, stroke: '#e2e8f0', strokeWidth: 1 }),
    Array.from({ length: N }, (_, i) => ui.circle({ key: 'phase' + i, cx: () => 900 + swing()[i][0] * 220, cy: () => 215 + swing()[i][1] * 220, r: 6, fill: hue(i) })),
    ui.text({ key: 'time', x: 60, y: 30, content: () => `t = ${time().toFixed(1)} s`, fontSize: 15, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
  ] };
});
