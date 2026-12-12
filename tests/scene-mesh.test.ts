import { expect, test } from 'bun:test';
import { normaliseScene } from '../src-ui/model/scene';

const positions = new Float32Array([1,0,0, 3,0,0, 1,2,0]);
const indices = new Uint32Array([0,1,2]);
const mesh = (geometry: unknown) => normaliseScene([{ kind: 'mesh3d', key: 'face', shape: 'indexed', pos: [0,0,0], unlit: true, geometry }], []).scene[0];

test('indexed meshes snapshot typed buffers as plain data', () => {
  const colors = new Float32Array(12).fill(1);
  const record = mesh({ positions, indices, colors });
  colors.fill(0);
  expect(record.look).toBe('unlit');
  expect(record.geometry).toEqual({ positions: [...positions], indices: [...indices], colors: Array(12).fill(1) });
});

test('reject invalid geometry before it reaches the renderer', () => {
  for (const invalid of [{ indices: [0,1,3] }, { indices: [0,1,1.5] }, { positions: [...positions, 0] },
    { normals: [0,1,0] }, { colors: Array(12).fill(-1) }, { positions: Array(9).fill(1e60) }]) {
    expect(() => mesh({ positions, indices, ...invalid })).toThrow();
  }
});

test('roughness and metallic pass through, default to null and reject out-of-range values', () => {
  const item = (extra: Record<string, unknown>) => normaliseScene([{ kind: 'mesh3d', key: 'm', shape: 'sphere', pos: [0,0,0], ...extra }], []).scene[0];
  expect(item({})).toMatchObject({ rough: null, metal: null, look: 'matte' });
  expect(item({ roughness: 0.2, metallic: 1, glass: true })).toMatchObject({ rough: 0.2, metal: 1, look: 'glass' });
  expect(mesh({ positions, indices })).toMatchObject({ rough: null, metal: null });
  expect(normaliseScene([{ kind: 'mesh3d', key: 'i', shape: 'indexed', pos: [0,0,0], geometry: { positions, indices }, roughness: 0.4 }], []).scene[0].rough).toBe(0.4);
  for (const bad of [{ roughness: -0.1 }, { metallic: 1.5 }, { roughness: NaN }, { metallic: '1' }, { roughness: 0.5, unlit: true }])
    expect(() => item(bad)).toThrow();
});
