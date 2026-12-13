/**
 * The rotation that points a camera at a target, in the engine's convention:
 * a camera looks down its local -Z with +Y up, and `rotation` is Euler angles
 * in radians applied in `EulerRot::XYZ` order (`Quat::from_euler`), so
 * R = Rx(x) · Ry(y) · Rz(z) (`iron_document::geom::Affine3::from_trs`).
 *
 * Read off R's columns: right = R·x̂, up = R·ŷ and back = R·ẑ = -forward.
 * With cx = cos x and so on,
 *
 *   back  = [ sy,        -sx·cy,                cx·cy               ]
 *   up    = [ -cy·sz,    cx·cz - sx·sy·sz,      sx·cz + cx·sy·sz    ]
 *   right = [ cy·cz,     cx·sz + sx·sy·cz,      sx·sz - cx·sy·cz    ]
 *
 * so y = asin(back.x), x = atan2(-back.y, back.z), z = atan2(-up.x, right.x).
 *
 * Edge cases, each deterministic:
 * - Forward parallel to `up` (looking straight down or up with the default
 *   +Y): no roll is implied, so right is the world axis least aligned with
 *   forward (ties prefer X, then Y), made perpendicular to it. Looking straight
 *   down gives [-π/2, 0, 0], straight up [π/2, 0, 0]: the limit of pitching a
 *   level camera with no yaw.
 * - Forward along ±X is XYZ's gimbal lock (y = ±π/2): x is fixed at 0 and z
 *   carries the roll.
 * - `position` equal to `target`, a zero `up`, or a non-finite or non-3D
 *   input throws a RangeError: there is no direction to look along.
 */

export type Euler = [number, number, number];

const EPS = 1e-9;

type V = [number, number, number];

function vec(name: string, v: number[] | undefined): V {
  if (!Array.isArray(v) || v.length !== 3 || !v.every(Number.isFinite)) {
    throw new RangeError(`lookAt: ${name} must be three finite numbers, got ${JSON.stringify(v)}`);
  }
  return [v[0], v[1], v[2]];
}

const sub = (a: V, b: V): V => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: V, b: V) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: V, b: V): V => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const len = (a: V) => Math.hypot(a[0], a[1], a[2]);
const scale = (a: V, s: number): V => [a[0] * s, a[1] * s, a[2] * s];
/** Drop -0 and float dust so exact orientations give exact, clean angles. */
const tidy = (a: number) => (Math.abs(a) < 1e-12 ? 0 : a);

/**
 * Euler XYZ rotation (radians) for a camera at `position` looking at `target`,
 * with `up` (default +Y) kept as near to the view's up as possible.
 */
export function lookAt(position: number[], target: number[], up: number[] = [0, 1, 0]): Euler {
  const p = vec('position', position);
  const t = vec('target', target);
  const u0 = vec('up', up);
  const d = sub(p, t);
  const dl = len(d);
  if (!(dl > EPS * Math.max(1, len(p), len(t)))) {
    throw new RangeError(`lookAt: position and target coincide (${JSON.stringify(position)})`);
  }
  const ul = len(u0);
  if (!(ul > 0)) throw new RangeError('lookAt: up must be a nonzero vector');
  const back = scale(d, 1 / dl);

  let right = cross(scale(u0, 1 / ul), back);
  let rl = len(right);
  if (rl < 1e-6) {
    // Forward is (nearly) along up: pick the world axis least aligned with it.
    const axes: V[] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
    let a = axes[0];
    for (const c of axes) if (Math.abs(dot(c, back)) < Math.abs(dot(a, back)) - EPS) a = c;
    right = sub(a, scale(back, dot(a, back)));
    rl = len(right);
  }
  right = scale(right, 1 / rl);
  const upv = cross(back, right);

  const cy = Math.hypot(back[1], back[2]);
  const y = Math.atan2(tidy(back[0]), cy);
  let x: number;
  let z: number;
  if (cy > 1e-7) {
    x = Math.atan2(tidy(-back[1]), tidy(back[2]));
    z = Math.atan2(tidy(-upv[0]), tidy(right[0]));
  } else {
    // Gimbal lock (forward along ±X): with x = 0, right.y = sz and up.y = cz.
    x = 0;
    z = Math.atan2(tidy(right[1]), tidy(upv[1]));
  }
  return [tidy(x), tidy(y), tidy(z)];
}
