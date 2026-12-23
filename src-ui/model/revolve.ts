/** Kernel geometry in local coordinates. The axis is +X and angles run
 * from +Y toward +Z. Repeated profile points give distinct edge normals. */
type ProfilePoint = [x: number, radius: number, nx?: number, nr?: number];
type Revolution = { segments?: number; start?: number; sweep?: number };
type Sleeve = Revolution & { from: number; to: number; inner?: number; outer: number; steps?: number };
type Arrow = { length: number; shaftRadius: number; headRadius: number; headLength: number; segments?: number };
const tau = Math.PI * 2;

function dimensions({ segments = 32, start = 0, sweep = tau }: Revolution, rows: number) {
  if (
    !Number.isInteger(segments) ||
    segments < 3 ||
    !Number.isFinite(start) ||
    !(sweep > 0 && sweep <= tau) ||
    !Number.isInteger(rows) ||
    rows < 2 ||
    rows * (segments + 1) > 1_000_000
  )
    throw Error('invalid revolution resolution or angle');
  return { segments, start, sweep };
}

export function lathe({ profile, ...options }: Revolution & { profile: ProfilePoint[] }) {
  const { segments, start, sweep } = dimensions(options, profile.length);
  const positions = new Float32Array(3 * profile.length * (segments + 1));
  const normals = new Float32Array(positions.length);
  const indices: number[] = [];
  for (let i = 0; i < profile.length; i++) {
    const [x, r, nx, nr] = profile[i];
    const [x0, r0] = profile[Math.max(i - 1, 0)],
      [x1, r1] = profile[Math.min(i + 1, profile.length - 1)];
    const ax = nx ?? r0 - r1,
      radial = nr ?? x1 - x0,
      norm = Math.hypot(ax, radial);
    if (!(r >= 0 && norm > 0) || ![x, r, norm].every(Number.isFinite)) throw Error('invalid lathe profile or normal');
    const prev = profile[i - 1];
    const join = prev && (prev[0] !== x || prev[1] !== r);
    for (let j = 0; j <= segments; j++) {
      const a = start + (sweep * j) / segments,
        c = Math.cos(a),
        s = Math.sin(a);
      const q = i * (segments + 1) + j,
        p = q - segments - 1;
      positions.set([x, r * c, r * s], 3 * q);
      normals.set([ax / norm, (radial * c) / norm, (radial * s) / norm], 3 * q);
      if (join && j < segments) {
        if (prev[1]) indices.push(p, p + 1, q);
        if (r) indices.push(p + 1, q + 1, q);
      }
    }
  }
  return { positions, normals, indices: new Uint32Array(indices) };
}

/** The same vertex order drives the surface and independent color jobs. */
function sleeve(options: Sleeve) {
  const { from, to, inner = 0, outer, steps = 1 } = options;
  if (
    !(to > from && inner >= 0 && outer > inner) ||
    ![from, to, outer].every(Number.isFinite) ||
    !Number.isInteger(steps) ||
    steps < 1
  )
    throw Error('invalid tube dimensions');
  const { segments, start, sweep } = dimensions(options, (steps + 1) * (inner ? 2 : 1) + 4);
  const profile: ProfilePoint[] = [
    [from, inner, -1, 0],
    [from, outer, -1, 0],
  ];
  const at = (i: number) => i === steps ? to : from + ((to - from) * i) / steps;
  for (let i = 0; i <= steps; i++) profile.push([at(i), outer, 0, 1]);
  profile.push([to, outer, 1, 0], [to, inner, 1, 0]);
  if (inner) for (let i = steps; i >= 0; i--) profile.push([at(i), inner, 0, -1]);
  const ends = sweep === tau ? [] : [start, start + sweep];
  return { segments, start, sweep, profile, ends, steps, at, inner, outer };
}

export function tube(options: Sleeve) {
  const o = sleeve(options);
  const mesh = lathe(o);
  if (!o.ends.length) return mesh;
  const extra = 4 * (o.steps + 1);
  const positions = new Float32Array(mesh.positions.length + 3 * extra),
    normals = new Float32Array(positions.length);
  positions.set(mesh.positions);
  normals.set(mesh.normals);
  const indices = new Uint32Array(mesh.indices.length + 12 * o.steps);
  indices.set(mesh.indices);
  let v = mesh.positions.length / 3,
    k = mesh.indices.length;
  for (const [side, a] of o.ends.entries()) {
    const c = Math.cos(a),
      s = Math.sin(a),
      sign = side ? 1 : -1;
    for (let i = 0; i <= o.steps; i++) {
      for (const r of [o.inner, o.outer]) {
        positions.set([o.at(i), r * c, r * s], 3 * v);
        normals.set([0, -sign * s, sign * c], 3 * v++);
      }
      if (!i) continue;
      const p = v - 4;
      indices.set(side ? [p, p + 2, p + 1, p + 1, p + 2, p + 3] : [p, p + 1, p + 2, p + 1, p + 3, p + 2], k);
      k += 6;
    }
  }
  return { positions, normals, indices };
}

export function tubeColors(options: Sleeve, sample: (x: number) => [number, number, number, number]) {
  const o = sleeve(options);
  const colors = new Float32Array(4 * (o.profile.length * (o.segments + 1) + o.ends.length * 2 * (o.steps + 1)));
  let k = 0;
  function row(x: number, n: number) {
    const rgba = sample(x);
    if (rgba.length !== 4 || !rgba.every((v) => v >= 0 && v <= 1))
      throw Error('tubeColors requires linear RGBA in [0,1]');
    for (let j = 0; j < n; j++) {
      colors.set(rgba, k);
      k += 4;
    }
  }
  for (const [x] of o.profile) row(x, o.segments + 1);
  for (const _ of o.ends) for (let i = 0; i <= o.steps; i++) row(o.at(i), 2);
  return colors;
}

export function arrow({ length, shaftRadius: r, headRadius: h, headLength: d, segments }: Arrow) {
  if (!(length > d && d > 0 && h > r && r > 0)) throw Error('invalid arrow dimensions');
  const a = length - d;
  return lathe({
    segments,
    profile: [
      [0, 0, -1, 0],
      [0, r, -1, 0],
      [0, r, 0, 1],
      [a, r, 0, 1],
      [a, r, -1, 0],
      [a, h, -1, 0],
      [a, h, h, d],
      [length, 0, h, d],
    ],
  });
}
