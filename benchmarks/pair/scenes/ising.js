// The Ising model, live: a sweep a frame over 96 by 96 spins, with its magnetisation and energy over time.
defineModel(({ a }, ui) => {
  const N = 96, H = 240, T = () => 1.6 + 2.2 * a();
  let s = 12345;
  const rand = () => (s = (s * 48271) % 2147483647) / 2147483647, spins = ui.buffer(Float32Array.from({ length: N * N }, () => (rand() < 0.5 ? 1 : -1)));
  const log = ui.state([[0, 0]]);
  ui.tick(() => {
    const t = T();
    let m = 0, e = 0;
    spins.edit((v) => {
      for (let k = 0; k < N * N / 2; k++) { const i = Math.floor(rand() * N * N), x = i % N, y = i - x, d = 2 * v[i] * (v[y + (x + 1) % N] + v[y + (x + N - 1) % N] + v[(i + N) % (N * N)] + v[(i + N * N - N) % (N * N)]); if (d <= 0 || rand() < Math.exp(-d / t)) v[i] = -v[i]; }
      for (let i = 0; i < N * N; i++) { const x = i % N; m += v[i]; e -= v[i] * (v[i - x + (x + 1) % N] + v[(i + N) % (N * N)]); }
    });
    log.update((l) => [...l, [m / N / N, e / N / N]].slice(-H));
  });
  const last = () => log()[log().length - 1], curve = (k, y, h) => () => { const l = log(), p = new Float32Array(Math.max(4, 2 * l.length)); for (let i = 0; i < p.length / 2; i++) { p[2 * i] = 480 + i * 620 / H; p[2 * i + 1] = y - h * l[Math.min(i, l.length - 1)][k]; } return p; };
  return { scene: [
    ui.raster({ key: 'spins', x: 50, y: 40, width: 370, height: 370, cols: N, rows: N, values: spins, palette: ['#1e3a8a', '#fef3c7'], lo: -1, hi: 1 }),
    [['Magnetisation', 130, 80, -1, 1, 0, '#2563eb'], ['Energy', 210, 80, -2, 0, 1, '#dc2626']].map(([name, y, h, lo, hi, k, c], n) => [
      [lo, (lo + hi) / 2, hi].map((v, i) => [ui.line({ key: name + i, x1: 480, y1: y + n * 60 - h * v, x2: 1100, y2: y + n * 60 - h * v, stroke: '#e2e8f0', strokeWidth: 1 }), ui.text({ key: name + '-t' + i, x: 472, y: y + n * 60 - h * v, textAnchor: 'end', content: v.toFixed(1), fontSize: 11, fill: '#64748b', dominantBaseline: 'middle' })]),
      ui.path({ key: name + '-curve', xy: curve(k, y + n * 60, h), fill: 'none', stroke: c, strokeWidth: 2 }),
      ui.text({ key: name, x: 480, y: y + n * 60 - h * hi - 14, content: () => `${name} ${last()[k].toFixed(3)}`, fontSize: 14, fontWeight: 600, fill: c, dominantBaseline: 'middle' }),
    ]),
    ui.text({ key: 'T', x: 1100, y: 26, textAnchor: 'end', content: () => `T = ${T().toFixed(2)}`, fontSize: 16, fontWeight: 600, fill: '#0f172a', dominantBaseline: 'middle' }),
  ] };
});
