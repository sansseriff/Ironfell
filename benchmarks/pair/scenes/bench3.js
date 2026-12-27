// The same rays in space, turned about the axis.
defineModel(({ rays, radius }, ui) => {
  const at = ([x, y], turn) => [(x - 60) / 550, -0.25 + y / 260 * Math.cos(turn), y / 260 * Math.sin(turn)], colors = ['#2563eb', '#dc2626'];
  const lens = ui.derived(() => {
    const N = 32, M = 10, p = [], ix = [], r = radius();
    for (const s of [-1, 1]) for (let i = 0; i <= M; i++) for (let j = 0; j < N; j++) { const y = 112 * i / M, x = s < 0 ? 430 + r - Math.sqrt(r * r - y * y) : 476 - r + Math.sqrt(r * r - y * y); p.push(...at([x, y], j / N * 2 * Math.PI)); }
    for (let s = 0; s < 2; s++) for (let i = 0; i < M; i++) for (let j = 0; j < N; j++) { const o = s * (M + 1) * N, q = o + i * N + j, w = o + i * N + (j + 1) % N; ix.push(...(s ? [q, w, q + N, w, w + N, q + N] : [q, q + N, w, w, q + N, w + N])); }
    return { positions: Float32Array.from(p), indices: Uint32Array.from(ix) };
  });
  return { scene: [
    ui.mesh3d({ key: 'lens', shape: 'indexed', geometry: lens, color: '#7dd3fc', roughness: 0.2 }),
    colors.map((c, k) => Array.from({ length: 24 }, (_, i) => ui.polyline3({ key: `r${k}-${i}`, points: () => rays()[k * 2][i % 2 ? 9 : 7].map((p) => at(p, i / 24 * 2 * Math.PI)), color: c }))),
    ui.mesh3d({ key: 'screen', shape: 'box', pos: [1.88, -0.25, 0], scale: [0.02, 0.9, 0.9], color: '#e2e8f0', roughness: 0.8 }),
  ] };
});
