defineModel(({ heights }, ui) => {
  const N = 40, row = ui.derived(() => Array.from(heights().slice(20 * N, 21 * N))), most = ui.derived(() => Math.max(...row().map(Math.abs)));
  return { scene: [
    ui.raster({ key: 'map', x: 50, y: 40, width: 360, height: 360, cols: N, rows: N, values: heights, colormap: 'rdbu', lo: -1, hi: 1 }),
    ui.line({ key: 'cut', x1: 50, y1: 225, x2: 410, y2: 225, stroke: '#0f172a', strokeWidth: 1.5, strokeDasharray: '6 4' }),
    [-1, -0.5, 0, 0.5, 1].map((v, i) => [ui.line({ key: 'g' + i, x1: 480, y1: 220 - v * 150, x2: 1100, y2: 220 - v * 150, stroke: '#e2e8f0', strokeWidth: 1 }), ui.text({ key: 'gt' + i, x: 470, y: 220 - v * 150, textAnchor: 'end', content: v.toFixed(1), fontSize: 11, fill: '#64748b', dominantBaseline: 'middle' })]),
    ui.path({ key: 'curve', xy: () => Float32Array.from(row().flatMap((v, i) => [480 + i * 620 / (N - 1), 220 - v * 150])), fill: 'none', stroke: '#7c3aed', strokeWidth: 2.5 }),
    Array.from({ length: N }, (_, i) => ui.circle({ key: 'p' + i, cx: 480 + i * 620 / (N - 1), cy: () => 220 - row()[i] * 150, r: 3.5, fill: '#7c3aed' })),
    ui.text({ key: 'most', x: 480, y: 40, content: () => `Largest here ${most().toFixed(3)}`, fontSize: 15, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
  ] };
});
