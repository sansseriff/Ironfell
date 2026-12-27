defineModel(({ pads, vias }, ui) => {
  const at = (p, y) => [p.x / 480, y, p.y / 480 - 0.35];
  return { scene: [
    ui.mesh3d({ key: 'slab', shape: 'box', pos: [0.95, -0.42, 0], scale: [2, 0.05, 0.8], color: '#166534', roughness: 0.5 }),
    Array.from({ length: 70 }, (_, i) => [
      ui.mesh3d({ key: 'p' + i, shape: 'cylinder', pos: () => at(pads()[i], -0.39), scale: [0.05, 0.012, 0.05], color: '#f59e0b', roughness: 0.3 }),
      ui.mesh3d({ key: 'v' + i, shape: 'cylinder', pos: () => at(vias()[i], -0.42), scale: [0.028, 0.09, 0.028], color: i % 5 ? '#cbd5e1' : '#64748b', roughness: 0.3 }),
      ui.mesh3d({ key: 'b' + i, shape: 'sphere', pos: () => at(pads()[i], -0.36), scale: [0.045, 0.045, 0.045], color: '#e2e8f0', roughness: 0.25 }),
    ]),
  ] };
});
