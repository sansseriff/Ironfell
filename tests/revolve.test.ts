import { expect, test } from 'bun:test';
import { ui, normaliseScene } from '../src-ui/model/scene';
import { packAnswer } from '../src-ui/runtime/columns';

function check(g: ReturnType<typeof ui.lathe>) {
  // Every triangle winds toward its vertex normals.
  const v = (p: Float32Array, i: number) => p.slice(3 * i, 3 * i + 3);
  for (let t = 0; t < g.indices.length; t += 3) {
    const [i, j, k] = g.indices.slice(t, t + 3);
    const a = v(g.positions, i),
      b = v(g.positions, j).map((x, d) => x - a[d]),
      c = v(g.positions, k).map((x, d) => x - a[d]);
    const n = v(g.normals, i);
    expect(
      n[0] * (b[1] * c[2] - b[2] * c[1]) + n[1] * (b[2] * c[0] - b[0] * c[2]) + n[2] * (b[0] * c[1] - b[1] * c[0]),
    ).toBeGreaterThan(0);
  }
}

test('closed, hollow and partial sleeves use the same vertex order as field-only updates', () => {
  for (const inner of [0, 1])
    for (const sweep of [Math.PI * 2, Math.PI / 3]) {
      const o = { from: 0, to: 1, inner, outer: 2, sweep, steps: 4, segments: 12 };
      const mesh = ui.tube(o);
      const colors = ui.tubeColors(o, (x) => [x, 0, 0, 1]);
      expect(colors.length * 3).toBe(mesh.positions.length * 4);
      for (let i = 0; i < colors.length / 4; i++) expect(colors[4 * i]).toBe(mesh.positions[3 * i]);
      check(mesh);
    }
});
test('a lathe keeps sharp edges and rejects invalid resolutions', () => {
  check(
    ui.lathe({
      profile: [
        [0, 1],
        [1, 2],
        [2, 1],
      ],
    }),
  );
  expect(() => ui.tube({ from: 0, to: 1, outer: 1, steps: 2e9 })).toThrow();
  expect(() => ui.tube({ from: 0, to: 1, outer: 1, inner: 1 })).toThrow();
  expect(() =>
    ui.lathe({
      profile: [
        [0, 1],
        [1, -1],
      ],
    }),
  ).toThrow();
});
test('arrow copies share packet columns and keep distinct keys and poses', () => {
  const g = ui.arrow({ length: 4, shaftRadius: 0.3, headRadius: 0.6, headLength: 1 });
  check(g);
  const { scene, columns } = normaliseScene(
    ui.copies(g, [
      { key: 'a', pos: [1, 2, 3] },
      { key: 'b', pos: [3, 2, 1] },
    ]),
    [],
  );
  expect(scene[1].key).toBe('b');
  expect([scene[1].x3, scene[1].y3, scene[1].z3]).toEqual([3, 2, 1]);
  expect(packAnswer({ data: {}, scene }, undefined, true, columns).payload.__ironColumns.streams).toHaveLength(3);
});
