defineModel(({ joints, tip, path }, ui) => {
  const L = [0.52, 0.42, 0.2], O = [0.45, -0.25, 0];
  // The ends of each part, in the plane the arm stands in.
  const ends = ui.derived(() => { const [turn, ...bends] = joints(), out = [[...O]]; let r = 0, y = O[1], s = 0; bends.forEach((b, i) => { s += b; r += L[i] * Math.cos(s); y += L[i] * Math.sin(s); out.push([O[0] + r * Math.cos(turn), y, r * Math.sin(turn)]); }); return out; });
  const part = (i) => { const [p, q] = [ends()[i], ends()[i + 1]], d = q.map((v, k) => v - p[k]); return { mid: p.map((v, k) => v + d[k] / 2), turn: [0, -Math.atan2(d[2], d[0]), Math.atan2(d[1], Math.hypot(d[0], d[2]))] }; };
  const parts = L.map((_, i) => ui.derived(() => part(i)));
  return { scene: [
    ui.mesh3d({ key: 'base', shape: 'cylinder', pos: [O[0], -0.5, 0], scale: [0.26, 0.5, 0.26], color: '#334155', roughness: 0.5 }),
    L.map((l, i) => ui.mesh3d({ key: 'link' + i, shape: 'box', pos: () => parts[i]().mid, rot: () => parts[i]().turn, scale: [l, 0.09 - i * 0.015, 0.09 - i * 0.015], color: ['#f97316', '#fb923c', '#64748b'][i], roughness: 0.4 })),
    [0, 1, 2, 3].map((i) => ui.mesh3d({ key: 'joint' + i, shape: 'sphere', pos: () => ends()[i], scale: [0.13 - i * 0.02, 0.13 - i * 0.02, 0.13 - i * 0.02], color: '#1e293b', roughness: 0.3 })),
    ui.polyline3({ key: 'path', points: () => path().map(([x, y, z]) => [x + O[0], y, z]), color: '#dc2626' }),
    Array.from({ length: 12 }, (_, i) => ui.mesh3d({ key: 'crate' + i, shape: 'box', pos: [1.35 + (i % 4) * 0.16, -0.68 + Math.floor(i / 4) * 0.13, -0.35], scale: [0.14, 0.12, 0.14], color: i % 2 ? '#a16207' : '#ca8a04', roughness: 0.8 })),
  ] };
});
