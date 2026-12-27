// The optical bench: what `trace` gives, drawn flat.
defineModel(({ rays, focus, radius }, ui) => {
  const Y = 200, colors = ['#2563eb', '#16a34a', '#dc2626'];
  const lens = () => { const r = radius(), h = 112, s = r - Math.sqrt(r * r - h * h); return `M${430 + s} ${Y - h}A${r} ${r} 0 0 0 ${430 + s} ${Y + h}L${476 - s} ${Y + h}A${r} ${r} 0 0 0 ${476 - s} ${Y - h}Z`; };
  return { scene: [
    ui.line({ key: 'axis', x1: 40, y1: Y, x2: 1110, y2: Y, stroke: '#94a3b8', strokeWidth: 1, strokeDasharray: '8 5' }),
    colors.map((c, k) => Array.from({ length: 11 }, (_, i) => ui.path({ key: `ray${k}-${i}`, xy: () => Float32Array.from(rays()[k][i].flatMap(([x, y]) => [x, Y + y])), fill: 'none', stroke: c, strokeWidth: 1.2, opacity: 0.7 }))),
    ui.path({ key: 'lens', d: lens, fill: '#bae6fd', stroke: '#0369a1', strokeWidth: 2, opacity: 0.75 }),
    colors.map((c, k) => [
      ui.line({ key: 'f' + k, x1: () => focus()[k], y1: Y - 60 - k * 18, x2: () => focus()[k], y2: Y + 60, stroke: c, strokeWidth: 1.5 }),
      ui.text({ key: 'l' + k, x: () => focus()[k] + 6, y: Y - 60 - k * 18, content: () => `${(focus()[k] - 453).toFixed(1)} mm`, fontSize: 13, fill: c, dominantBaseline: 'middle' }),
    ]),
    ui.text({ key: 'title', x: 40, y: 40, content: () => `Surfaces of radius ${radius().toFixed(0)} mm`, fontSize: 18, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
  ] };
});
