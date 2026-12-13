import { describe, expect, test } from 'bun:test';
import { lookAt } from '../src-ui/model/look-at';

// An independent model of the engine's camera: build R from elementary
// rotation matrices as Rx · Ry · Rz (glam `EulerRot::XYZ`, as
// `Affine3::from_trs` composes it), then project world points into camera
// space with Rᵀ(q - p). The camera looks down -Z with +Y up, so a point the
// camera looks at is at camera-space (0, 0, -distance).
type M = number[][];
type V = [number, number, number];
const mul = (a: M, b: M): M => a.map((row) => b[0].map((_, j) => row.reduce((s, _, k) => s + row[k] * b[k][j], 0)));
const rx = (t: number): M => [[1, 0, 0], [0, Math.cos(t), -Math.sin(t)], [0, Math.sin(t), Math.cos(t)]];
const ry = (t: number): M => [[Math.cos(t), 0, Math.sin(t)], [0, 1, 0], [-Math.sin(t), 0, Math.cos(t)]];
const rz = (t: number): M => [[Math.cos(t), -Math.sin(t), 0], [Math.sin(t), Math.cos(t), 0], [0, 0, 1]];
const rotation = ([x, y, z]: number[]): M => mul(mul(rx(x), ry(y)), rz(z));
const apply = (m: M, v: number[]): V => [0, 1, 2].map((i) => m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]) as V;
const transpose = (m: M): M => m[0].map((_, j) => m.map((row) => row[j]));
const sub = (a: number[], b: number[]): V => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: number[], b: number[]) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const norm = (a: number[]): V => { const l = Math.hypot(a[0], a[1], a[2]); return [a[0] / l, a[1] / l, a[2] / l]; };

/** Where a world point lands in the camera's frame: +x right, +y up, -z ahead. */
function project(position: number[], euler: number[], q: number[]): V {
  return apply(transpose(rotation(euler)), sub(q, position));
}

function close(a: number[], b: number[], tol = 1e-9) {
  expect(a.length).toBe(b.length);
  a.forEach((v, i) => expect(Math.abs(v - b[i])).toBeLessThanOrEqual(tol));
}

/** The camera at `p` sees `t` dead ahead, and `up` is screen-up (rolled, never upside down). */
function expectAimed(p: number[], t: number[], up: number[], e: number[]) {
  e.forEach((a) => expect(Number.isFinite(a)).toBe(true));
  const dist = Math.hypot(...sub(t, p));
  close(project(p, e, t), [0, 0, -dist], 1e-9 * Math.max(1, dist));
  const R = rotation(e);
  const right = apply(R, [1, 0, 0]);
  const camUp = apply(R, [0, 1, 0]);
  const f = norm(sub(t, p));
  const u = norm(up);
  const horizontal = sub(u, f.map((c) => c * dot(u, f)));
  if (Math.hypot(...horizontal) > 1e-3) {
    // up has a component across the view: right stays level and up points up.
    expect(Math.abs(dot(right, u))).toBeLessThan(1e-9);
    expect(dot(camUp, u)).toBeGreaterThan(0);
  }
}

describe('lookAt: known orientations', () => {
  test('default camera pose looks down -Z', () => {
    expect(lookAt([0, 0, 5], [0, 0, 0])).toEqual([0, 0, 0]);
    expect(lookAt([2, 3, 4], [2, 3, -10])).toEqual([0, 0, 0]);
  });

  test('yaw: looking along -X and +X is a quarter turn about Y', () => {
    close(lookAt([5, 0, 0], [0, 0, 0]), [0, Math.PI / 2, 0]);
    close(lookAt([-5, 0, 0], [0, 0, 0]), [0, -Math.PI / 2, 0]);
  });

  test('pitch: a camera above and behind looks down by the elevation angle', () => {
    close(lookAt([0, 5, 5], [0, 0, 0]), [-Math.PI / 4, 0, 0]);
    close(lookAt([0, -5, 5], [0, 0, 0]), [Math.PI / 4, 0, 0]);
  });

  test('looking back along +Z keeps up and flips right', () => {
    const e = lookAt([0, 0, -5], [0, 0, 0]);
    expectAimed([0, 0, -5], [0, 0, 0], [0, 1, 0], e);
    close(apply(rotation(e), [1, 0, 0]), [-1, 0, 0]);
    close(apply(rotation(e), [0, 1, 0]), [0, 1, 0]);
  });

  test('screen projections: right is right and up is up', () => {
    const p = [6, 4, 8];
    const e = lookAt(p, [0, 0, 0]);
    // The world +Y axis above the target appears above screen centre.
    expect(project(p, e, [0, 1, 0])[1]).toBeGreaterThan(0);
    // From the +X+Z quadrant looking at the origin, world (+1, 0, -1) is to the right.
    expect(project(p, e, [1, 0, -1])[0]).toBeGreaterThan(0);
    expect(project(p, e, [-1, 0, 1])[0]).toBeLessThan(0);
  });

  test('a custom up rolls the camera', () => {
    // Looking down -Z with +X up: a quarter roll, world +X is screen up, world +Y screen left.
    const e = lookAt([0, 0, 5], [0, 0, 0], [1, 0, 0]);
    close(e, [0, 0, -Math.PI / 2]);
    close(project([0, 0, 5], e, [1, 0, 0]), [0, 1, -5]);
    close(project([0, 0, 5], e, [0, 1, 0]), [-1, 0, -5]);
    // Up need not be unit or perpendicular to the view.
    close(lookAt([0, 0, 5], [0, 0, 0], [3, 0, 7]), e);
  });
});

describe('lookAt: vertical and gimbal-lock cases are deterministic', () => {
  test('straight down and straight up: no yaw, no roll', () => {
    close(lookAt([0, 10, 0], [0, 0, 0]), [-Math.PI / 2, 0, 0]);
    close(lookAt([3, 10, -2], [3, 0, -2]), [-Math.PI / 2, 0, 0]);
    close(lookAt([0, -10, 0], [0, 0, 0]), [Math.PI / 2, 0, 0]);
    // Straight down, screen up is world -Z (the level camera's forward).
    close(project([0, 10, 0], lookAt([0, 10, 0], [0, 0, 0]), [0, 0, -1]), [0, 1, -10]);
  });

  test('nearly vertical stays finite and aimed', () => {
    for (const off of [1e-3, 1e-7, 1e-9, 1e-12, 1e-15]) {
      for (const p of [[off, 10, 0], [0, 10, off], [-off, -10, off]]) {
        expectAimed(p, [0, 0, 0], [0, 1, 0], lookAt(p, [0, 0, 0]));
      }
    }
  });

  test('forward along ±X with a roll (y = ±π/2)', () => {
    for (const p of [[5, 0, 0], [-5, 0, 0], [5, 1e-9, 0]]) {
      for (const up of [[0, 1, 0], [0, 0, 1], [0, 1, 1], [0, -1, 0.2]]) {
        const e = lookAt(p, [0, 0, 0], up);
        expectAimed(p, [0, 0, 0], up, e);
      }
    }
  });

  test('forward along a custom up falls back without NaN', () => {
    for (const [p, up] of [[[0, 0, 5], [0, 0, 1]], [[5, 0, 0], [1, 0, 0]], [[1, 1, 1], [2, 2, 2]]]) {
      const e = lookAt(p, [0, 0, 0], up);
      expectAimed(p, [0, 0, 0], up, e);
    }
  });
});

describe('lookAt: random poses', () => {
  test('aims at the target with up preserved, matching an independent rotation model', () => {
    let s = 0x1ca7;
    const r = () => ((s = (s * 1103515245 + 12345) % 2 ** 31) / 2 ** 31) * 2 - 1;
    for (let i = 0; i < 2000; i++) {
      const p = [r() * 50, r() * 50, r() * 50];
      const t = [r() * 50, r() * 50, r() * 50];
      const up = i % 3 === 0 ? [0, 1, 0] : [r(), r(), r()];
      const e = lookAt(p, t, i % 3 === 0 ? undefined : up);
      expect(Math.abs(e[1])).toBeLessThanOrEqual(Math.PI / 2 + 1e-12);
      expectAimed(p, t, up, e);
    }
  });
});

describe('lookAt: degenerate input', () => {
  test('coincident position and target throw', () => {
    expect(() => lookAt([1, 2, 3], [1, 2, 3])).toThrow(RangeError);
    expect(() => lookAt([1e6, 0, 0], [1e6, 0, 0])).toThrow(/coincide/);
  });

  test('a zero up throws', () => {
    expect(() => lookAt([0, 0, 5], [0, 0, 0], [0, 0, 0])).toThrow(/up/);
  });

  test('malformed vectors throw', () => {
    expect(() => lookAt([0, 0], [0, 0, 0])).toThrow(/position/);
    expect(() => lookAt([0, 0, 5], [0, NaN, 0])).toThrow(/target/);
    expect(() => lookAt([0, 0, 5], [0, 0, 0], [0, Infinity, 0])).toThrow(/up/);
  });
});
