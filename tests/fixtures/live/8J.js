// The lenses turned as closed glass bodies, with the detector on a rail and the traced rays. 1 unit = 10 mm.
const K = 0.1, ZC = 80, YA = 2.2, SEG = 64, RINGS = 14;
const sagAt = (c, y) => c * y * y / (1 + Math.sqrt(Math.max(0, 1 - c * c * y * y)));
const at = z => (z - ZC) * K;
function lens(ui, front, back) {
  const H = front.h, line = [];
  for (let i = 0; i <= RINGS; i++) { const r = H * i / RINGS, q = front.c * r; line.push([front.z + sagAt(front.c, r), r, -Math.sqrt(Math.max(0, 1 - q * q)), q]); }
  line.push([front.z + sagAt(front.c, H), H, 0, 1], [back.z + sagAt(back.c, H), H, 0, 1]);
  for (let i = RINGS; i >= 0; i--) { const r = H * i / RINGS, q = back.c * r; line.push([back.z + sagAt(back.c, r), r, Math.sqrt(Math.max(0, 1 - q * q)), -q]); }
  return ui.lathe({ profile: line.map(([z,r,nz,nr]) => [at(z),r*K,nz,nr]), segments: SEG });
}

defineModel(({ rx, tr }, ui) => {
  const scene = [], S = i => rx().surfaces[i], post = (key, z, h) => scene.push(ui.mesh3d({ key, shape: 'cylinder', pos: () => [at(z()), 0.2 + h / 2, 0], scale: [0.16, h, 0.16], color: '@steel', metallic: 0.4 }));
  scene.push(ui.mesh3d({ key: 'rail', shape: 'box', pos: () => [at(rx().ZMAX / 2), 0.1, 0], scale: () => [rx().ZMAX * K + 0.4, 0.2, 0.7], color: '@steel', metallic: 0.3 }));
  post('post1', () => (S(0).z + S(1).z) / 2, YA - 1.5); post('post2', () => (S(2).z + S(3).z) / 2, YA - 1.5); post('post3', () => rx().detZ + 0.8, YA - 1.6);
  scene.push(ui.mesh3d({ key: 'detector', shape: 'box', pos: () => [at(rx().detZ) + 0.07, YA, 0], scale: [0.12, 3, 3], color: '@accent', roughness: 0.6 }));
  scene.push(ui.each(() => tr().rays, r => 'ray' + r.key, r => ui.polyline3({ points: () => r().points.map(([z, y, x]) => [at(z), YA + y * K, -x * K]), color: () => rx().colors[r().li], opacity: 0.85 })));
  scene.push(ui.mesh3d({ key: 'lens1', shape: 'indexed', pos: [0, YA, 0], geometry: () => lens(ui, S(0), S(1)), color: '@glass-1', opacity: 0.45, roughness: 0.08 }));
  scene.push(ui.mesh3d({ key: 'lens2', shape: 'indexed', pos: [0, YA, 0], geometry: () => lens(ui, S(2), S(3)), color: '@glass-2', opacity: 0.45, roughness: 0.08 }));
  return { scene };
});
