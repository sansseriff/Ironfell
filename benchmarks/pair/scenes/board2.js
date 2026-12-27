defineModel(({ pads, vias, gaps, pitch }, ui) => ({ scene: [
  Array.from({ length: 70 }, (_, i) => { const p = () => pads()[i], v = () => vias()[i]; return [
    ui.path({ key: 't' + i, xy: () => Float32Array.of(p().x, p().y, v().x, v().y, v().x, 356), fill: 'none', stroke: i % 5 ? '#b45309' : '#94a3b8', strokeWidth: 3, opacity: 0.55 }),
    ui.circle({ key: 'p' + i, cx: () => p().x, cy: () => p().y, r: 12, fill: '#f59e0b' }),
    ui.circle({ key: 'v' + i, cx: () => v().x, cy: () => v().y, r: 7, fill: '#ffffff', stroke: () => (gaps()[Math.floor(i / 14)] < 8 ? '#dc2626' : '#15803d'), strokeWidth: 3 }),
  ]; }),
  ui.rect({ key: 'table', x: 960, y: 40, width: 170, height: 190, rx: 8, fill: '#f8fafc', stroke: '#cbd5e1', strokeWidth: 1 }),
  ui.text({ key: 'head', x: 974, y: 62, content: 'Row', fontSize: 12, fill: '#64748b', dominantBaseline: 'middle' }), ui.text({ key: 'head2', x: 1116, y: 62, textAnchor: 'end', content: 'Clearance', fontSize: 12, fill: '#64748b', dominantBaseline: 'middle' }),
  Array.from({ length: 5 }, (_, r) => [ui.text({ key: 'r' + r, x: 974, y: 92 + r * 26, content: String(r + 1), fontSize: 14, fill: '#0f172a', dominantBaseline: 'middle' }), ui.text({ key: 'g' + r, x: 1116, y: 92 + r * 26, textAnchor: 'end', content: () => `${(gaps()[r] / 40).toFixed(3)} mm`, fontSize: 14, fontWeight: 600, fill: () => (gaps()[r] < 8 ? '#dc2626' : '#15803d'), dominantBaseline: 'middle' })]),
  ui.text({ key: 'pitch', x: 960, y: 260, content: () => `Pitch ${(pitch() / 40).toFixed(2)} mm`, fontSize: 15, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
] }));
