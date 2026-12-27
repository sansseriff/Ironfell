defineModel(({ joints, all, tip, at, path }, ui) => {
  const names = ['base', 'shoulder', 'elbow', 'wrist'], colors = ['#2563eb', '#16a34a', '#ea580c', '#7c3aed'], X = 60, W = 620, deg = (v) => v * 180 / Math.PI, y = (v) => 210 - v * 52;
  return { scene: [
    [-180, -90, 0, 90, 180].map((v) => [ui.line({ key: 'g' + v, x1: X, y1: y(v * Math.PI / 180), x2: X + W, y2: y(v * Math.PI / 180), stroke: '#e2e8f0', strokeWidth: 1 }), ui.text({ key: 'gt' + v, x: X - 8, y: y(v * Math.PI / 180), textAnchor: 'end', content: v + '°', fontSize: 11, fill: '#64748b', dominantBaseline: 'middle' })]),
    names.map((n, k) => [
      ui.path({ key: n, xy: () => Float32Array.from(all().flatMap((j, i) => [X + W * i / 100, y(j[k])])), fill: 'none', stroke: colors[k], strokeWidth: 2 }),
      ui.circle({ key: n + '-dot', cx: () => X + W * at(), cy: () => y(joints()[k]), r: 6, fill: colors[k], stroke: '#ffffff', strokeWidth: 2 }),
      ui.text({ key: n + '-text', x: 720, y: 60 + k * 30, content: () => `${n} ${deg(joints()[k]).toFixed(1)}°`, fontSize: 16, fontWeight: 600, fill: colors[k], dominantBaseline: 'middle' }),
    ]),
    ui.line({ key: 'cursor', x1: () => X + W * at(), y1: 30, x2: () => X + W * at(), y2: 390, stroke: '#0f172a', strokeWidth: 1 }),
    ui.rect({ key: 'top', x: 900, y: 40, width: 230, height: 230, rx: 8, fill: '#f8fafc', stroke: '#cbd5e1', strokeWidth: 1 }),
    ui.path({ key: 'trace', xy: () => Float32Array.from(path().flatMap(([x, , z]) => [920 + x * 200, 155 + z * 200])), fill: 'none', stroke: '#94a3b8', strokeWidth: 2 }),
    ui.line({ key: 'reach', x1: 920, y1: 155, x2: () => 920 + tip()[0] * 200, y2: () => 155 + tip()[2] * 200, stroke: '#0f172a', strokeWidth: 4 }),
    ui.circle({ key: 'tip', cx: () => 920 + tip()[0] * 200, cy: () => 155 + tip()[2] * 200, r: 7, fill: '#dc2626' }),
  ] };
});
