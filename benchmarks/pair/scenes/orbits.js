// Planets by Kepler's equation, with trails, a transfer between two of them and how far apart they are.
defineModel(({ a }, ui) => {
  const t = ui.state(0), P = [['Mercury', 0.39, 0.206, 0.24, '#a8a29e', 4], ['Venus', 0.72, 0.007, 0.62, '#eab308', 6], ['Earth', 1, 0.017, 1, '#2563eb', 7], ['Mars', 1.52, 0.093, 1.88, '#dc2626', 5], ['Ceres', 2.05, 0.16, 3.1, '#78716c', 3]], X = 340, Y = 215, S = 92;
  ui.tick((dt) => t.update((x) => x + dt * (0.1 + a())));
  const place = ([, s, e, T], t) => { const M = 2 * Math.PI * t / T; let E = M; for (let i = 0; i < 6; i++) E -= (E - e * Math.sin(E) - M) / (1 - e * Math.cos(E)); return [X + S * s * (Math.cos(E) - e), Y + S * s * Math.sqrt(1 - e * e) * Math.sin(E) * 0.92]; };
  const now = P.map((p) => ui.derived(() => place(p, t()))), apart = (s) => { const [e, m] = [place(P[2], s), place(P[3], s)]; return Math.hypot(e[0] - m[0], e[1] - m[1]) / S; };
  return { scene: [
    P.map((p, i) => ui.path({ key: 'orbit' + i, xy: Float32Array.from({ length: 258 }, (_, k) => place(p, Math.floor(k / 2) / 128 * p[3])[k % 2]), fill: 'none', stroke: '#e2e8f0', strokeWidth: 1.5 })),
    P.map((p, i) => ui.path({ key: 'trail' + i, xy: () => { const n = 40, T = t(); return Float32Array.from({ length: 2 * n }, (_, k) => place(p, T - (n - 1 - Math.floor(k / 2)) * 0.012 * (1 + i))[k % 2]); }, fill: 'none', stroke: p[4], strokeWidth: 3, opacity: 0.45 })),
    ui.circle({ key: 'sun', cx: X, cy: Y, r: 14, fill: '#f59e0b' }),
    ui.line({ key: 'sight', x1: () => now[2]()[0], y1: () => now[2]()[1], x2: () => now[3]()[0], y2: () => now[3]()[1], stroke: '#94a3b8', strokeWidth: 1, strokeDasharray: '4 4' }),
    P.map((p, i) => [ui.circle({ key: p[0], cx: () => now[i]()[0], cy: () => now[i]()[1], r: p[5], fill: p[4] }), ui.text({ key: p[0] + '-name', x: () => now[i]()[0] + 10, y: () => now[i]()[1] - 10, content: p[0], fontSize: 12, fill: '#334155', dominantBaseline: 'middle' })]),
    ui.text({ key: 'title', x: 640, y: 60, content: () => `Earth to Mars: ${apart(t()).toFixed(2)} AU`, fontSize: 17, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
    ui.path({ key: 'far', xy: () => { const T = t(); return Float32Array.from({ length: 400 }, (_, k) => (k % 2 ? 330 - 80 * apart(T - (199 - (k >> 1)) * 0.02) : 640 + (k >> 1) * 2.3)); }, fill: 'none', stroke: '#7c3aed', strokeWidth: 2 }),
    [0, 1, 2].map((v) => [ui.line({ key: 'g' + v, x1: 640, y1: 330 - 80 * v, x2: 1100, y2: 330 - 80 * v, stroke: '#e2e8f0', strokeWidth: 1 }), ui.text({ key: 'gt' + v, x: 632, y: 330 - 80 * v, textAnchor: 'end', content: String(v), fontSize: 11, fill: '#64748b', dominantBaseline: 'middle' })]),
  ] };
});
