// A pipeline's first program: exact rays through a thick lens for three colours. It draws nothing.
defineModel(({ a }, ui) => {
  const bend = (d, n, r) => { const c = -(n[0] * d[0] + n[1] * d[1]), k = 1 - r * r * (1 - c * c); return [r * d[0] + (r * c - Math.sqrt(k)) * n[0], r * d[1] + (r * c - Math.sqrt(k)) * n[1]]; };
  const R = ui.derived(() => 210 + 260 * a());
  const ray = (y0, glass) => {
    const r = R(), t = 46, out = [[60, y0]];
    let p = [60, y0], d = [1, 0];
    for (const [cx, side, eta] of [[430 + r, -1, 1 / glass], [430 + t - r, 1, glass]]) {
      const q = [p[0] - cx, p[1]], b = q[0] * d[0] + q[1] * d[1], c = q[0] ** 2 + q[1] ** 2 - r * r, s = -b + side * Math.sqrt(Math.max(0, b * b - c));
      p = [p[0] + s * d[0], p[1] + s * d[1]];
      // The surface's normal, against the ray.
      d = bend(d, [(p[0] - cx) / r * -side, p[1] / r * -side], eta);
      out.push(p);
    }
    out.push([1090, p[1] + (1090 - p[0]) / d[0] * d[1]]);
    return out;
  };
  const rays = ui.derived(() => [1.53, 1.517, 1.508].map((g) => Array.from({ length: 11 }, (_, i) => ray((i - 5) * 20, g))));
  const focus = ui.derived(() => rays().map((c) => { const [p, q] = c[6].slice(2); return p[0] - p[1] * (q[0] - p[0]) / (q[1] - p[1]); }));
  return { outputs: { rays, focus, radius: R } };
});
