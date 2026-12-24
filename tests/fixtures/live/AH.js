// The heatsink's body, 1 unit = 10 mm: the base's six faces, then the pins, whose vertices the
// surface temperatures (another model) colour in the same order.
const S = 0.1, tb = 5, H = 25, r = 1.5, nx = 48, SEG = 20, LEVELS = [0, 0.05, 0.12, 0.22, 0.36, 0.52, 0.7, 0.86, 1];
function body(N) {
  const P = [], normals = [], I = [];
  const vert = (p, n) => { P.push(p[0] * S, p[1] * S, p[2] * S); normals.push(...n); return P.length / 3 - 1; };
  const grid = (nu, nv, at, n) => {
    const [o, u, v] = [at(0, 0), at(1, 0), at(0, 1)], du = u.map((a, i) => a - o[i]), dv = v.map((a, i) => a - o[i]), b0 = P.length / 3;
    const flip = (du[1] * dv[2] - du[2] * dv[1]) * n[0] + (du[2] * dv[0] - du[0] * dv[2]) * n[1] + (du[0] * dv[1] - du[1] * dv[0]) * n[2] < 0;
    for (let j = 0; j <= nv; j++) for (let i = 0; i <= nu; i++) vert(at(i / nu, j / nv), n);
    for (let j = 0; j < nv; j++) for (let i = 0; i < nu; i++) { const a = b0 + j * (nu + 1) + i, b = a + 1, c = a + nu + 1, d = c + 1; if (flip) I.push(a, c, b, b, c, d); else I.push(a, b, c, b, d, c); }
  };
  const X = u => -30 + 60 * u;
  grid(nx, 48, (u, v) => [X(u), tb, X(v)], [0, 1, 0]);
  grid(nx, 12, (u, v) => [X(u), 0, X(v)], [0, -1, 0]);
  grid(nx, 4, (u, v) => [X(u), tb * v, 30], [0, 0, 1]);
  grid(nx, 4, (u, v) => [X(u), tb * v, -30], [0, 0, -1]);
  grid(48, 4, (u, v) => [30, tb * v, X(u)], [1, 0, 0]);
  grid(120, 10, (u, v) => [-30, tb * v, X(u)], [-1, 0, 0]);
  const around = Array.from({ length: SEG }, (_, k) => [Math.cos(2 * Math.PI * k / SEG), Math.sin(2 * Math.PI * k / SEG)]), pitch = 60 / N;
  for (let i = 0; i < N; i++) for (let j = 0; j < N; j++) {
    const xp = -30 + (i + 0.5) * pitch, zp = -30 + (j + 0.5) * pitch;
    const rings = LEVELS.map(l => around.map(([c, s]) => vert([xp + r * c, tb + l * H, zp + r * s], [c, 0, s])));
    for (let l = 0; l < rings.length - 1; l++) for (let k = 0; k < SEG; k++) { const k1 = (k + 1) % SEG, [a, b, c, d] = [rings[l][k], rings[l][k1], rings[l + 1][k], rings[l + 1][k1]]; I.push(a, c, b, b, c, d); }
    const centre = vert([xp, tb + H, zp], [0, 1, 0]), top = around.map(([c, s]) => vert([xp + r * c, tb + H, zp + r * s], [0, 1, 0]));
    for (let k = 0; k < SEG; k++) I.push(centre, top[(k + 1) % SEG], top[k]);
  }
  return { positions: new Float32Array(P), normals: new Float32Array(normals), indices: new Uint32Array(I) };
}

defineModel(({ pins }, ui) => {
  const N = ui.derived(() => Math.round(Math.min(12, Math.max(4, pins())))), mesh = ui.derived(() => body(N()));
  return { outputs: { N, positions: () => mesh().positions, normals: () => mesh().normals, indices: () => mesh().indices } };
});
