import { expect, test } from 'bun:test';
import { INDEXED_MESH_LIMITS, INDEXED_MESH_SHAPE } from '../src-ui/runtime/protocol.generated';
import { normaliseScene } from '../src-ui/model/scene';

const positions = new Float32Array([1,0,0, 3,0,0, 1,2,0]);
const indices = new Uint32Array([0,1,2]);
const mesh = (geometry: unknown) => normaliseScene([{ kind: 'mesh3d', key: 'face', shape: INDEXED_MESH_SHAPE, pos: [0,0,0], unlit: true, geometry }], []).scene[0];

test('indexed meshes snapshot typed buffers before the next evaluation', () => {
  const colors = new Float32Array(12).fill(1);
  const record = mesh({ positions, indices, colors });
  colors.fill(0);
  expect(record.look).toBe('unlit');
  expect(record.geometry).toEqual({ positions, indices, colors: new Float32Array(12).fill(1) });
});

test('non-indexed meshes emit null geometry instead of a numeric sentinel', () => {
  const record = normaliseScene([{ kind: 'mesh3d', key: 'ball', shape: 'sphere', pos: [0,0,0] }], []).scene[0];
  expect(record.geometry).toBeNull();
  expect(() => normaliseScene([{ kind: 'mesh3d', key: 'ball', shape: 'sphere', pos: [0,0,0], geometry: { positions, indices } }], [])).toThrow(/geometry requires shape indexed/);
});

test('reject invalid geometry before it reaches the renderer', () => {
  for (const missing of [undefined, null, [], 'bad', 0]) {
    expect(() => mesh(missing)).toThrow(/indexed mesh requires geometry/);
  }
  for (const invalid of [
    { indices: [0,1,3] },
    { indices: [0,1,-1] },
    { indices: [0,1,1.5] },
    { indices: [0,1,NaN] },
    { indices: [] },
    { indices: new Uint32Array(INDEXED_MESH_LIMITS.maxIndices + 3) },
    { positions: [...positions, 0] },
    { positions: [0,0,0, 1,0,0] },
    { positions: new Float32Array(INDEXED_MESH_LIMITS.maxPositions + 3) },
    { positions: Array(9).fill(1e60) },
    { positions: new DataView(new ArrayBuffer(36)) },
    { positions: new BigInt64Array(9) },
    { normals: [0,1,0] },
    { normals: [] },
    { normals: null },
    { normals: Array(9).fill(1e60) },
    { normals: Array(9).fill(NaN) },
    { colors: Array(12).fill(-1) },
    { colors: Array(12).fill(1.1) },
    { colors: Array(12).fill(NaN) },
    { colors: [] },
    { colors: null },
    { uvs: [0,1] },
    { uvs: [0,1,0,1,0,NaN] },
  ]) {
    expect(() => mesh({ positions, indices, ...invalid })).toThrow();
  }
});

test('roughness and metallic pass through, default to null and reject out-of-range values', () => {
  const item = (extra: Record<string, unknown>) => normaliseScene([{ kind: 'mesh3d', key: 'm', shape: 'sphere', pos: [0,0,0], ...extra }], []).scene[0];
  expect(item({})).toMatchObject({ rough: null, metal: null, look: 'matte' });
  expect(item({}).castShadow).toBe(true);
  expect(item({ castShadow: false }).castShadow).toBe(false);
  expect(item({ roughness: 0.2, metallic: 1, glass: true })).toMatchObject({ rough: 0.2, metal: 1, look: 'glass' });
  expect(mesh({ positions, indices })).toMatchObject({ rough: null, metal: null });
  expect(normaliseScene([{ kind: 'mesh3d', key: 'i', shape: 'indexed', pos: [0,0,0], geometry: { positions, indices }, roughness: 0.4 }], []).scene[0].rough).toBe(0.4);
  for (const bad of [{ roughness: -0.1 }, { metallic: 1.5 }, { roughness: NaN }, { metallic: '1' }, { roughness: 0.5, unlit: true }])
    expect(() => item(bad)).toThrow();
});

test('a clipped primitive carries a validated section mesh and local plane', () => {
  const section = (plane: number[], cap: unknown) => normaliseScene([
    { kind: 'mesh3d', key: 'wall', shape: 'box', clip: { plane, cap } }
  ], []).scene[0].geometry;
  const plane = [0,0,1,0], cap = { positions, indices };
  expect(section(plane, cap)).toEqual({ surface: null, clip: { plane, cap } });
  for (const bad of [[0,0,0,1], [1,0,0,NaN], [0,1]]) expect(() => section(bad, cap)).toThrow(/clip.plane/);
  expect(() => section(plane, { positions, indices: [1,2,3] })).toThrow(/clip.cap/);
});
