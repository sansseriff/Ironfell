defineModel(({ swing }, ui) => {
  const N = 18, L = 0.62, at = (i) => { const q = swing()[i][0]; return [0.1 + i * 0.1, 0.2 - L * Math.cos(q), L * Math.sin(q)]; }, hue = (i) => ['#2563eb', '#0891b2', '#16a34a', '#ca8a04', '#ea580c', '#dc2626'][Math.floor(i / 3)];
  return { scene: [
    ui.mesh3d({ key: 'beam', shape: 'box', pos: [0.95, 0.22, 0], scale: [1.95, 0.04, 0.06], color: '#475569', roughness: 0.6 }),
    [0, 1].map((i) => ui.mesh3d({ key: 'leg' + i, shape: 'box', pos: [-0.02 + i * 1.94, -0.2, 0], scale: [0.04, 0.85, 0.06], color: '#475569', roughness: 0.6 })),
    Array.from({ length: N }, (_, i) => [
      ui.mesh3d({ key: 'rod' + i, shape: 'cylinder', pos: () => { const p = at(i); return [p[0], (p[1] + 0.2) / 2, p[2] / 2]; }, rot: () => [-swing()[i][0], 0, 0], scale: [0.012, L, 0.012], color: '#94a3b8', roughness: 0.4 }),
      ui.mesh3d({ key: 'bob' + i, shape: 'sphere', pos: () => at(i), scale: [0.09, 0.09, 0.09], color: hue(i), roughness: 0.3 }),
    ]),
  ] };
});
