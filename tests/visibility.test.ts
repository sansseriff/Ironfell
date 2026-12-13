import { describe, expect, test } from 'bun:test';
import { meshVisibility, type CameraView, type MeshHit, type MeshInfo, type Vec3, type VisibilityIO } from '../src-ui/model/visibility';

// A fake engine with spatial_query's conventions (src/engine_api.rs inspect_meshes): a camera at
// `origin` turned `yaw` radians about +Y, looking down its local −Z; unproject returns
// origin + R·((x − w/2)/f, (h/2 − y)/f, −1)·depth in f32; pick returns each mesh's nearest
// two-sided forward triangle hit, sorted by distance along the unit ray from the camera.
type Tri = [Vec3, Vec3, Vec3];
type FakeMesh = { id: string; tris: Tri[] };
const W = 800, H = 600, FOV = 0.8, F = (H / 2) / Math.tan(FOV / 2);

function engine(meshes: FakeMesh[], origin: Vec3 = [0, 0, 0], yaw = 0) {
  const c = Math.cos(yaw), s = Math.sin(yaw);
  const rot = (v: Vec3): Vec3 => [c * v[0] + s * v[2], v[1], -s * v[0] + c * v[2]];
  const inv = (v: Vec3): Vec3 => [c * v[0] - s * v[2], v[1], s * v[0] + c * v[2]];
  const ray = (p: [number, number]) => rot([(p[0] - W / 2) / F, (H / 2 - p[1]) / F, -1]);
  const info = (m: FakeMesh): MeshInfo => {
    const pts = m.tris.flat();
    const min = [0, 1, 2].map((a) => Math.min(...pts.map((p) => p[a]))) as Vec3, max = [0, 1, 2].map((a) => Math.max(...pts.map((p) => p[a]))) as Vec3;
    return { id: m.id, parent: null, asset: 'indexed', world: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], min, max };
  };
  const hitTri = (o: Vec3, d: Vec3, [a, b, cc]: Tri) => { // Möller–Trumbore, two-sided, forward only
    const e1 = sub(b, a), e2 = sub(cc, a), p = cross(d, e2), det = dot(e1, p);
    if (Math.abs(det) < 1e-12) return null;
    const t0 = sub(o, a), u = dot(t0, p) / det, q = cross(t0, e1), v = dot(d, q) / det, t = dot(e2, q) / det;
    return u >= 0 && v >= 0 && u + v <= 1 && t > 0 ? t : null;
  };
  const picks: [number, number][] = [];
  const io: VisibilityIO = {
    scene3d: async () => meshes.map(info),
    unproject: async (_v, pixel, depth) => ray(pixel).map((x, k) => Math.fround(origin[k] + x * depth)) as Vec3,
    pick: async (_v, pixel) => {
      picks.push(pixel);
      const r = ray(pixel), n = Math.hypot(...r), d = r.map((x) => x / n) as Vec3;
      const hits: MeshHit[] = [];
      for (const m of meshes) {
        const ts = m.tris.map((t) => hitTri(origin, d, t)).filter((t): t is number => t !== null);
        if (ts.length) { const t = Math.min(...ts); hits.push({ ...info(m), distance: t, point: d.map((x, k) => origin[k] + x * t) as Vec3, triangle: 0 }); }
      }
      return hits.sort((a, b) => a.distance - b.distance);
    },
  };
  const project = (p: Vec3) => { const l = inv(sub(p, origin)); return [W / 2 - F * l[0] / l[2], H / 2 + F * l[1] / l[2]]; };
  return { io, picks, project };
}
const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: Vec3, b: Vec3): Vec3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const quad = (a: Vec3, b: Vec3, c: Vec3, d: Vec3): Tri[] => [[a, b, c], [a, c, d]];
function box(id: string, min: Vec3, max: Vec3): FakeMesh {
  const v = (k: number): Vec3 => [k & 1 ? max[0] : min[0], k & 2 ? max[1] : min[1], k & 4 ? max[2] : min[2]];
  const faces = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
  return { id, tris: faces.flatMap(([a, b, c, d]) => quad(v(a), v(b), v(c), v(d))) };
}
const view: CameraView = { comp: '#1', camera: '#2', viewport: [W, H] };

describe('meshVisibility', () => {
  test('a box straight ahead is nearest in every sample', async () => {
    const { io, picks } = engine([box('#10', [-1, -1, -6], [1, 1, -4])]);
    const r = await meshVisibility(io, view, '#10');
    expect(r.status).toBe('nearest');
    expect(r.evidence).toBe('geometric-samples');
    expect(r.counts).toEqual({ samples: 16, nearest: 16, occluded: 0, miss: 0 });
    expect(r.nearClipped).toBe(false);
    expect(r.depth![0]).toBeCloseTo(4, 4);
    expect(r.depth![1]).toBeCloseTo(6, 4);
    expect(r.screen![0]).toBeCloseTo(W / 2 - F / 4, 2); // the front face, at depth 4, bounds it
    expect(picks.length).toBe(16);
  });

  test('a rotated, translated camera gives the same bounds as projecting the corners', async () => {
    const origin: Vec3 = [100, 3, -40], yaw = 1.1;
    const target = box('#10', [92, 1, -46], [94, 4, -43]);
    const { io, project } = engine([target], origin, yaw);
    const r = await meshVisibility(io, view, '#10');
    const corners = target.tris.flat().map(project);
    expect(r.screen![0]).toBeCloseTo(Math.min(...corners.map((p) => p[0])), 1);
    expect(r.screen![1]).toBeCloseTo(Math.min(...corners.map((p) => p[1])), 1);
    expect(r.screen![2]).toBeCloseTo(Math.max(...corners.map((p) => p[0])), 1);
    expect(r.screen![3]).toBeCloseTo(Math.max(...corners.map((p) => p[1])), 1);
    expect(r.status).toBe('nearest');
  });

  test('off screen: exact, no picks', async () => {
    const { io, picks } = engine([box('#10', [50, -1, -6], [52, 1, -4])]);
    const r = await meshVisibility(io, view, '#10');
    expect(r.status).toBe('outside-frame');
    expect(r.reason).toBe('off-screen');
    expect(r.screen![0]).toBeGreaterThan(W);
    expect(r.inFrame).toBeNull();
    expect(picks.length).toBe(0);
  });

  test('behind the camera: outside the frame, no bounds', async () => {
    const { io, picks } = engine([box('#10', [-1, -1, 4], [1, 1, 6])]);
    const r = await meshVisibility(io, view, '#10');
    expect(r).toMatchObject({ status: 'outside-frame', reason: 'behind-near-plane', screen: null, nearClipped: true });
    expect(picks.length).toBe(0);
  });

  test('a box through the near plane is clipped there instead of projecting corners behind the camera', async () => {
    const { io } = engine([box('#10', [-1, -3, -5], [1, -2, 3])]); // a floor plank running under and behind the camera
    const r = await meshVisibility(io, view, '#10');
    expect(r.nearClipped).toBe(true);
    expect(r.depth![0]).toBeCloseTo(0.1, 4);
    expect(r.screen![3]).toBeGreaterThan(H); // its near end, clipped at 0.1, lands far below the frame
    expect(r.inFrame![3]).toBe(H);
    expect(r.screen!.every(Number.isFinite)).toBe(true);
    expect(r.status).toBe('nearest');
  });

  test('geometry nearer than the near plane does not occlude', async () => {
    const veil = { id: '#11', tris: quad([-1, -1, -0.05], [1, -1, -0.05], [1, 1, -0.05], [-1, 1, -0.05]) };
    const meshes = [box('#10', [-1, -1, -6], [1, 1, -4]), veil];
    const clipped = await meshVisibility(engine(meshes).io, view, '#10');
    expect(clipped.status).toBe('nearest');
    expect(clipped.occluders).toEqual([]);
    const shown = await meshVisibility(engine(meshes).io, view, '#10', { near: 0.01 });
    expect(shown.status).toBe('occluded');
    expect(shown.occluders).toEqual([{ id: '#11', samples: 16 }]);
  });

  test('crossed meshes each occlude the other on one side', async () => {
    const a = { id: '#a', tris: quad([-2, -1, -4], [2, -1, -6], [2, 1, -6], [-2, 1, -4]) }; // near on the left
    const b = { id: '#b', tris: quad([-2, -1, -6], [2, -1, -4], [2, 1, -4], [-2, 1, -6]) }; // near on the right
    const { io } = engine([a, b]);
    const ra = await meshVisibility(io, view, '#a'), rb = await meshVisibility(io, view, '#b');
    // Perspective shrinks each quad's far half, so outer rows miss there; the split is still mirrored.
    expect(ra.counts).toEqual(rb.counts);
    for (const [r, other, nearSide] of [[ra, '#b', -1], [rb, '#a', 1]] as const) {
      expect(r.status).toBe('nearest');
      expect(r.counts.nearest).toBeGreaterThan(0);
      expect(r.counts.occluded).toBeGreaterThan(0);
      expect(r.occluders).toEqual([{ id: other, samples: r.counts.occluded }]);
      const side = (hit: string) => r.samples.filter((s) => s.hit === hit).map((s) => Math.sign(s.pixel[0] - W / 2));
      expect(side('nearest').every((x) => x === nearSide)).toBe(true);
      expect(side('occluded').every((x) => x === -nearSide)).toBe(true);
    }
  });

  test('fully covered: occluded, with the cover named', async () => {
    const { io } = engine([box('#10', [-1, -1, -8], [1, 1, -7]), box('#wall', [-5, -5, -3], [5, 5, -2.5])]);
    const r = await meshVisibility(io, view, '#10', { grid: 3 });
    expect(r.status).toBe('occluded');
    expect(r.counts).toEqual({ samples: 9, nearest: 0, occluded: 9, miss: 0 });
    expect(r.samples[0].by).toEqual(['#wall']);
  });

  test('in frame but no sample hits a sparse mesh', async () => {
    const corner = (x: number, y: number) => [[x, y, -5], [x + 0.1 * Math.sign(-x), y, -5], [x, y + 0.1 * Math.sign(-y), -5]] as Tri;
    const { io } = engine([{ id: '#10', tris: [corner(-1, -1), corner(1, 1)] }]); // two specks at its box's corners
    const r = await meshVisibility(io, view, '#10', { grid: 2 });
    expect(r.status).toBe('no-sample-hits');
    expect(r.inFrame).not.toBeNull();
    expect(r.counts.miss).toBe(4);
  });

  test('coplanar meshes are tied, not occluding', async () => {
    const face = quad([-1, -1, -5], [1, -1, -5], [1, 1, -5], [-1, 1, -5]);
    const { io } = engine([{ id: '#10', tris: face }, { id: '#11', tris: face }]);
    const r = await meshVisibility(io, view, '#10', { grid: 1 });
    expect(r.status).toBe('nearest');
    expect(r.samples[0].tied).toEqual(['#11']);
  });

  test('bounds the work and rejects unknown targets', async () => {
    const { io, picks } = engine([box('#10', [-1, -1, -6], [1, 1, -4])]);
    expect((await meshVisibility(io, view, '#10', { grid: 100 })).counts.samples).toBe(64);
    expect(picks.length).toBe(64);
    await expect(meshVisibility(io, view, '#99')).rejects.toThrow('not an evaluated mesh');
    await expect(meshVisibility(io, { ...view, viewport: [0, 600] }, '#10')).rejects.toThrow('viewport');
  });
});
