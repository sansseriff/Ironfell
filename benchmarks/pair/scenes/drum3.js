defineModel(({ heights }, ui) => {
  const N = 40, indices = Uint32Array.from({ length: (N - 1) * (N - 1) * 6 }, (_, k) => { const q = Math.floor(k / 6), i = q % (N - 1), j = Math.floor(q / (N - 1)); return [[0, 0], [0, 1], [1, 0], [1, 0], [0, 1], [1, 1]].map(([x, y]) => (j + y) * N + i + x)[k % 6]; });
  const geometry = () => { const h = heights(), p = new Float32Array(N * N * 3), n = new Float32Array(N * N * 3), at = (i, j) => h[Math.min(N - 1, Math.max(0, j)) * N + Math.min(N - 1, Math.max(0, i))] * 0.16;
    for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) { const o = (j * N + i) * 3, dx = (at(i - 1, j) - at(i + 1, j)) * (N - 1) / 3.2, dz = (at(i, j - 1) - at(i, j + 1)) * (N - 1) / 2, l = Math.hypot(dx, 1, dz); p[o] = 0.15 + 1.6 * i / (N - 1); p[o + 1] = -0.25 + at(i, j); p[o + 2] = -0.5 + j / (N - 1); n[o] = dx / l; n[o + 1] = 1 / l; n[o + 2] = dz / l; }
    return { positions: p, normals: n, indices }; };
  return { scene: [ui.mesh3d({ key: 'skin', shape: 'indexed', geometry, color: '#38bdf8', roughness: 0.4 }), [[0.1, 0.95], [0.1, 1.8]].map(() => null), Array.from({ length: 8 }, (_, i) => ui.mesh3d({ key: 'post' + i, shape: 'cylinder', pos: [0.15 + (i % 4) * 1.6 / 3, -0.5, i < 4 ? -0.52 : 0.52], scale: [0.05, 0.5, 0.05], color: '#475569', roughness: 0.6 }))] };
});
