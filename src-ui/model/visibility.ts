/**
 * Is a 3D mesh in a camera's frame, and what covers it? (mission M2: "screen
 * bounds, visibility versus geometric hits, occlusion".) Built only on the
 * SDK's spatial reads, so the camera model is exactly the engine's:
 *
 * - `scene3d` gives the target's evaluated world box (by stable id);
 * - `unproject` (four calls) recovers the engine's pinhole camera, which then
 *   projects the box's corners in JS and clips its edges at the near plane, so
 *   a box that crosses or sits behind the camera still gets honest bounds
 *   (`iron.project` refuses points behind the camera);
 * - `pick` is sampled on a small grid inside the box's on-screen part.
 *
 * What it proves: "outside the frame" is exact (the mesh lies in its box).
 * Everything else is geometric evidence from a few rays: it ignores opacity,
 * glass, materials and depth precision, and a sample grid can miss thin parts.
 * It never claims raster visibility; capture the view for that.
 */

export type Vec3 = [number, number, number];
export type Box = [number, number, number, number];
export interface CameraView { comp: string; camera: string; viewport: [number, number] }
export interface MeshInfo { id: string; parent: string | null; asset: string; world: number[]; min: Vec3; max: Vec3 }
export interface MeshHit extends MeshInfo { distance: number; point: Vec3; triangle: number }

/** The SDK reads it uses (`iron.scene3d`, `iron.unproject`, `iron.pick`). */
export interface VisibilityIO {
  scene3d(comp: string): Promise<MeshInfo[]>;
  unproject(view: CameraView, pixel: [number, number], depth: number): Promise<Vec3>;
  pick(view: CameraView, pixel: [number, number]): Promise<MeshHit[]>;
}

export interface VisibilityOptions {
  /** Samples per axis inside the on-screen box, 1..8 (default 4: 16 picks, at most 64). */
  grid?: number;
  /** Near clip distance, world units along the view axis (default 0.1, the renderer's). */
  near?: number;
}

export interface VisibilitySample {
  /** CSS px in the viewport, top-left origin. */
  pixel: [number, number];
  /** nearest: the target is the first hit past the near plane; occluded: hit, but other meshes are nearer;
   *  miss: the ray crosses the target's box but not its triangles. */
  hit: 'nearest' | 'occluded' | 'miss';
  /** The target's hit, axial depth from the camera. */
  depth?: number;
  /** Meshes hit nearer than the target, nearest first. */
  by?: string[];
  /** Meshes hit at the target's own depth (coplanar, a z-fight): counted as nearest, but undecided. */
  tied?: string[];
}

export interface Visibility {
  target: string;
  /** outside-frame: exact, no part of the mesh can be drawn. no-sample-hits: in frame, but no sample ray hit it
   *  (thin, hollow or between samples: raise grid or capture). occluded: every hit sample had a nearer mesh.
   *  nearest: at least one sample sees it first (counts say how much). */
  status: 'outside-frame' | 'no-sample-hits' | 'occluded' | 'nearest';
  /** Why it is outside the frame. */
  reason?: 'behind-near-plane' | 'off-screen';
  evidence: 'geometric-samples';
  near: number;
  /** The world box clipped at the near plane, projected: CSS px, may extend past the viewport; null when behind. */
  screen: Box | null;
  /** screen ∩ viewport: where the samples were taken. */
  inFrame: Box | null;
  /** True when part of the box is nearer than the near plane (so its bounds were clipped). */
  nearClipped: boolean;
  /** Axial depth range of the clipped box. */
  depth: [number, number] | null;
  counts: { samples: number; nearest: number; occluded: number; miss: number };
  /** Meshes nearer than the target in some samples, most samples first (at most 10). */
  occluders: { id: string; samples: number }[];
  samples: VisibilitySample[];
}

const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const scale = (a: Vec3, k: number): Vec3 => [a[0] * k, a[1] * k, a[2] * k];
const lerp = (a: Vec3, b: Vec3, t: number): Vec3 => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

/** The engine's pinhole camera, read back through `unproject`: pixel [x, y] at axial depth d is
 *  origin + forward·d + (right·(x − w/2) + down·(y − h/2))·d. Wide offsets keep f32 error small. */
async function pinhole(io: VisibilityIO, view: CameraView) {
  const [w, h] = view.viewport;
  const centre: [number, number] = [w / 2, h / 2];
  const [c1, c2, r1, d1] = await Promise.all([
    io.unproject(view, centre, 1), io.unproject(view, centre, 2),
    io.unproject(view, [w, h / 2], 1), io.unproject(view, [w / 2, h], 1),
  ]);
  const forward = sub(c2, c1), right = scale(sub(r1, c1), 2 / w), down = scale(sub(d1, c1), 2 / h);
  const origin = sub(c1, forward);
  const ff = dot(forward, forward), rr = dot(right, right), dd = dot(down, down);
  const depth = (p: Vec3) => dot(sub(p, origin), forward) / ff;
  const project = (p: Vec3): [number, number] => {
    const v = sub(p, origin), z = depth(p);
    return [w / 2 + dot(v, right) / (rr * z), h / 2 + dot(v, down) / (dd * z)];
  };
  return { depth, project };
}

/** The box's corners in front of the near plane, plus where its edges cross it. */
function clipBox(min: Vec3, max: Vec3, depth: (p: Vec3) => number, near: number) {
  const corners = Array.from({ length: 8 }, (_, k): Vec3 => [k & 1 ? max[0] : min[0], k & 2 ? max[1] : min[1], k & 4 ? max[2] : min[2]]);
  const z = corners.map(depth);
  const kept: Vec3[] = corners.filter((_, k) => z[k] >= near);
  for (let a = 0; a < 8; a++) for (const bit of [1, 2, 4]) {
    const b = a | bit;
    if (b !== a && (z[a] - near) * (z[b] - near) < 0) kept.push(lerp(corners[a], corners[b], (near - z[a]) / (z[b] - z[a])));
  }
  return { kept, clipped: z.some((d) => d < near) };
}

/** Where a 3D mesh (stable id) lands in a camera view, and sampled geometric evidence of what covers it. */
export async function meshVisibility(io: VisibilityIO, view: CameraView, target: string, options: VisibilityOptions = {}): Promise<Visibility> {
  const [w, h] = view?.viewport ?? [];
  if (!(w > 0 && h > 0 && Number.isFinite(w) && Number.isFinite(h))) throw new Error('visibility: view.viewport must be [width, height] in CSS px');
  const near = options.near ?? 0.1;
  if (!(near > 0 && Number.isFinite(near))) throw new Error('visibility: near must be a positive number');
  const grid = Math.min(8, Math.max(1, Math.round(options.grid ?? 4)));
  const [meshes, camera] = await Promise.all([io.scene3d(view.comp), pinhole(io, view)]);
  const mesh = meshes.find((m) => m.id === target);
  if (!mesh) throw new Error(`visibility: ${target} is not an evaluated mesh in ${view.comp} (see iron.scene3d)`);

  const result: Visibility = {
    target, status: 'outside-frame', evidence: 'geometric-samples', near, screen: null, inFrame: null, nearClipped: false, depth: null,
    counts: { samples: 0, nearest: 0, occluded: 0, miss: 0 }, occluders: [], samples: [],
  };
  const { kept, clipped } = clipBox(mesh.min, mesh.max, camera.depth, near);
  result.nearClipped = clipped;
  if (!kept.length) return { ...result, reason: 'behind-near-plane' };
  const zs = kept.map(camera.depth), px = kept.map(camera.project);
  result.depth = [Math.max(near, Math.min(...zs)), Math.max(...zs)];
  const screen: Box = [Math.min(...px.map((p) => p[0])), Math.min(...px.map((p) => p[1])), Math.max(...px.map((p) => p[0])), Math.max(...px.map((p) => p[1]))];
  result.screen = screen;
  const frame: Box = [Math.max(0, screen[0]), Math.max(0, screen[1]), Math.min(w, screen[2]), Math.min(h, screen[3])];
  if (frame[0] > frame[2] || frame[1] > frame[3]) return { ...result, reason: 'off-screen' };
  result.inFrame = frame;

  const pixels: [number, number][] = [];
  for (let j = 0; j < grid; j++) for (let i = 0; i < grid; i++)
    pixels.push([frame[0] + ((i + 0.5) / grid) * (frame[2] - frame[0]), frame[1] + ((j + 0.5) / grid) * (frame[3] - frame[1])]);
  const picks = await Promise.all(pixels.map((p) => io.pick(view, p)));
  const blockers = new Map<string, number>();
  result.samples = picks.map((all, k): VisibilitySample => {
    // The renderer clips geometry nearer than the near plane, so it cannot cover anything.
    const hits = all.filter((hit) => camera.depth(hit.point) >= near * (1 - 1e-6));
    const mine = hits.find((hit) => hit.id === target);
    if (!mine) return { pixel: pixels[k], hit: 'miss' };
    const tol = 1e-5 * Math.max(1, mine.distance);
    const by = hits.filter((hit) => hit.id !== target && hit.distance < mine.distance - tol).map((hit) => hit.id);
    const tied = hits.filter((hit) => hit.id !== target && Math.abs(hit.distance - mine.distance) <= tol).map((hit) => hit.id);
    for (const id of by) blockers.set(id, (blockers.get(id) ?? 0) + 1);
    const sample: VisibilitySample = { pixel: pixels[k], hit: by.length ? 'occluded' : 'nearest', depth: camera.depth(mine.point) };
    if (by.length) sample.by = by;
    if (tied.length) sample.tied = tied;
    return sample;
  });
  const count = (hit: VisibilitySample['hit']) => result.samples.filter((s) => s.hit === hit).length;
  result.counts = { samples: pixels.length, nearest: count('nearest'), occluded: count('occluded'), miss: count('miss') };
  result.occluders = [...blockers].map(([id, samples]) => ({ id, samples })).sort((a, b) => b.samples - a.samples).slice(0, 10);
  result.status = result.counts.nearest ? 'nearest' : result.counts.occluded ? 'occluded' : 'no-sample-hits';
  return result;
}
