// A robot arm's joints from where its tip should be, for the views that show them.
defineModel(({ a }, ui) => {
  const L = [0.52, 0.42, 0.2], path = (s) => { const w = 2 * Math.PI * s; return [0.72 + 0.2 * Math.cos(w), -0.12 + 0.2 * Math.sin(2 * w), 0.34 * Math.sin(w)]; };
  const joints = (s) => {
    const [x, y, z] = path(s), turn = Math.atan2(z, x), r = Math.hypot(x, z), wx = r, wy = y + L[2] + 0.25, d = Math.min(L[0] + L[1] - 1e-3, Math.hypot(wx, wy)), e = Math.acos((d * d - L[0] ** 2 - L[1] ** 2) / (2 * L[0] * L[1]));
    const up = Math.atan2(wy, wx) + Math.atan2(L[1] * Math.sin(e), L[0] + L[1] * Math.cos(e));
    return [turn, up, -e, -Math.PI / 2 - up + e];
  };
  const all = Array.from({ length: 101 }, (_, i) => joints(i / 100)), now = ui.derived(() => joints(a()));
  return { outputs: { joints: now, all, tip: () => path(a()), at: a, path: Array.from({ length: 101 }, (_, i) => path(i / 100)) } };
});
