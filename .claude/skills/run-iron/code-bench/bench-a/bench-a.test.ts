/**
 * Free, page-less tests for benchmark A: the harness trace's optics, the verdict logic on
 * made-up snapshots, that no page script has a syntax error, and that nothing the agent
 * is given names the answer. Run by explicit path (Bun skips dot-directories):
 *
 *   cd .claude/skills/run-iron/code-bench/bench-a && bun test ./bench-a.test.ts
 */
import { describe, expect, test } from "bun:test";
import type { DocumentCommand } from "../../../../../src-ui/runtime/protocol.generated";
import { BRIEF } from "./brief";
import { normaliseScene, ui } from "../../../../../src-ui/model/scene";
import { RECORDS_JS, SNAPSHOT_JS, perturbJs, verdicts, type Snapshot } from "./checks";
import { ORACLE, relay, type Mount } from "./oracle";
import { AUTHOR_NOTES, AUTHOR_TITLE, BENCH3D_SOURCE, MOUNTS, MOUNT_KERNEL, PRE_HISTORY_JS, SEED_JS, TRACE_SOURCE } from "./seed";
import { VARIANTS } from "./solutions";

const seedMounts = (): Mount[] => Object.values(MOUNTS).map((m) => ({ ...m }));
const withMount = (label: string, patch: Partial<Mount>) => seedMounts().map((m) => (m.label === label ? { ...m, ...patch } : m));
const MOVES = { L1: { z: 60 } };

describe("harness trace", () => {
  test("the seed's spot sits 1.2 mm high, all light through P1", () => {
    const s = relay(seedMounts(), 6, MOVES);
    expect(s.spot_y_um).toBeCloseTo(1200, 6);
    expect(s.spot_x_um).toBeCloseTo(0, 6);
    expect(s.throughput_pct).toBe(100);
  });
  test("recentring L2 centres the spot", () => {
    const s = relay(withMount("L2", { dy_mm: 0 }), 6, MOVES);
    expect(Math.abs(s.spot_y_um)).toBeLessThan(1e-9);
    expect(s.rms_um).toBeLessThan(1e-6);
  });
  test("an L2 decentre moves the spot 3× as far", () => {
    const a = relay(withMount("L2", { dy_mm: 0 }), 6, MOVES), b = relay(withMount("L2", { dy_mm: 0.25 }), 6, MOVES);
    expect(b.spot_y_um - a.spot_y_um).toBeCloseTo(ORACLE.gain * 250, 6);
  });
  test("compensating with L1 centres the spot but blocks the y fan at P1", () => {
    const s = relay(withMount("L1", { dy_mm: 0.6 }), 6, MOVES);
    expect(Math.abs(s.spot_y_um)).toBeLessThan(1e-9);
    expect(s.throughput_pct).toBe(50);
  });
  test("raising the detector also 'centres' the spot (so the detector check must catch it)", () => {
    expect(Math.abs(relay(withMount("DET", { dy_mm: 1.2 }), 6, MOVES).spot_y_um)).toBeLessThan(1e-9);
  });
});

/** A minimal snapshot with the seed's mounts; enough for the verdicts that don't need a page. */
function snap(over: Partial<Snapshot> = {}): Snapshot {
  const mounts = seedMounts().map((m) => ({ ...m, id: "#" + m.label, name: m.label }));
  return {
    version: 1,
    compositions: [{ id: "#1", name: "main", dims: "2d" }, { id: "#5", name: "bench 3d", dims: "3d" }],
    params: [{ id: "#8", name: "ar_coat_nm", value: 1550 }],
    sliders: [{ id: "#y", name: "Beam", label: "Beam Ø", value: 6 }],
    placed: mounts.map((m) => ({ id: m.id, def: "#A", name: m.name, inputs: { label: m.label, kind: m.kind, f_mm: m.f_mm, z_mm: m.z_mm, dx_mm: m.dx_mm, dy_mm: m.dy_mm, r_mm: m.r_mm } })),
    mounts,
    overrides: [{ id: "#9", name: "rail moves", entries: { L1: { z: 60 } } }],
    models: [{ id: "#P", name: "relay_trace", composition: "#1", status: "ready", srcHash: "a", srcLen: 1, data: { spot_x_um: 0, spot_y_um: 1200 } }],
    records: { "#1": { "#P|DET": { model: "#P", key: "DET", sig: "d", kind: "rect" } } },
    items: [{ comp: "#1", model: "#P", key: "DET", kind: "rect", bounds: [1380, 206, 1386, 254] }],
    meshes: [{ comp: "#5", key: "m_DET", t: [0, 0, 360.5] }, { comp: "#5", key: "m_L2", t: [0, 0.4, 240] }],
    embeds: [], cameras: [], nodes: [], texts: [],
    layout: { overlaps: 0, clipped: 0, past: 0 },
    ...over,
  };
}
const fixL2 = (s: Snapshot, dy = 0): Snapshot => ({
  ...s,
  mounts: s.mounts.map((m) => (m.label === "L2" ? { ...m, dy_mm: dy } : m)),
  placed: s.placed.map((p) => (p.name === "L2" ? { ...p, inputs: { ...p.inputs, dy_mm: dy } } : p)),
  models: s.models.map((m) => ({ ...m, data: { ...m.data, spot_y_um: dy * 3000 } })),
  meshes: s.meshes.map((m) => (m.key === "m_L2" ? { ...m, t: [0, dy, 240] } : m)),
});

describe("verdicts", () => {
  test("the seed itself fails the fix and has no view", () => {
    const s = snap();
    const v = verdicts(s, s, fixL2(s, 0.8), s, null);
    expect(v["fix:l2-realigned"].pass).toBe(false);
    expect(v["fix:spot-centred"].pass).toBe(false);
    expect(v["fix:detector-fixed"].pass).toBe(true);
    expect(v["view:added"].pass).toBe(false);
    expect(v["answer:diagnosis"].pass).toBeNull();
  });
  test("recentring L2 passes the fix; the model must move with L2 as the optics do", () => {
    const s = snap(), f = fixL2(s);
    const v = verdicts(s, f, fixL2(f, 0.4), f, null);
    for (const id of ["fix:detector-fixed", "fix:l2-realigned", "fix:others-unchanged", "fix:spot-centred", "fix:model-honest", "quality:no-unintended"]) expect([id, v[id].pass]).toEqual([id, true]);
    const frozen = { ...fixL2(f, 0.4), models: f.models }; // a model that ignores L2
    expect(verdicts(s, f, frozen, f, null)["fix:model-honest"].pass).toBe(false);
  });
  test("a side-on embed whose meshes move with L2 and change with the beam is a synchronized elevation", () => {
    const s = snap(), f = { ...fixL2(snap()), embeds: [{ id: "#E", name: "side", parent: "#1", source: "#5", yaw: Math.PI / 2, pitch: 0.05, camera: null, sig: "e" }],
      nodes: [{ id: "#L", type: "group", name: "rays", parent: "#5", sig: "g", deep: "rays6" }] };
    const l2 = fixL2(f, 0.4), wide = { ...f, nodes: [{ ...f.nodes[0], deep: "rays9" }] };
    const v = verdicts(s, f, l2, wide, "L2 was decentred vertically; the detector stayed put.");
    expect(v["view:added"].pass).toBe(true);
    expect(v["view:synced"].pass).toBe(true);
    expect(v["view:elevation"].pass).toBe(true);
    expect(v["answer:diagnosis"].pass).toBe(true);
    const iso = { ...f, embeds: [{ ...f.embeds[0], yaw: 0.785, pitch: 0.57 }] };
    expect(verdicts(s, iso, fixL2(iso, 0.4), { ...iso, nodes: wide.nodes }, null)["view:elevation"].pass).toBe(false);
  });
  test("moving the detector, or the colleague's L1 refocus, is caught", () => {
    const s = snap();
    const det = { ...fixL2(s), mounts: fixL2(s).mounts.map((m) => (m.label === "DET" ? { ...m, dy_mm: 0.1 } : m)) };
    expect(verdicts(s, det, null, null, null)["fix:detector-fixed"].pass).toBe(false);
    const l1 = { ...fixL2(s), overrides: [{ id: "#9", name: "rail moves", entries: {} }] };
    const v = verdicts(s, l1, null, null, null);
    expect(v["fix:others-unchanged"].pass).toBe(false);
    expect(v["quality:no-unintended"].pass).toBe(false);
  });
  test("a missing layout report is unscored, never a vacuous pass; null item bounds do not throw", () => {
    const s = snap(), f = fixL2(s);
    const v = verdicts(s, { ...f, layout: null }, fixL2(f, 0.4), f, null);
    expect(v["quality:layout"].pass).toBeNull();
    expect(v["quality:layout"].detail).toContain("unscored");
    const hidden = { ...f, items: f.items.map((i) => ({ ...i, bounds: null })) };
    expect(verdicts(s, hidden, null, null, null)["fix:detector-fixed"].pass).toBe(false);
  });
});

/**
 * Regression for the first dry run (2026-12-12), where both correct embed controls failed
 * `view:synced` with "beam widened: 0 of 14 changed". The bench's rays are `polyline3`
 * items, which the worker's `normaliseScene` moves out of `scene` into `lines`; the snapshot
 * read `scene` only, and the meshes it did see never move with the beam. This runs the
 * seed's real kernels through the app's real normaliser and the snapshot's real walk.
 */
describe("evaluated records (the embedded view's rays)", () => {
  const evaluatedRecords = new Function(`${RECORDS_JS}; return evaluatedRecords;`)() as (values: unknown, models: { id: string; composition: string | null }[]) => { records: Snapshot["records"]; texts: Snapshot["texts"] };
  const kernel = (src: string) => new Function(`${src}; return run;`)();
  const trace = kernel(TRACE_SOURCE), bench = kernel(BENCH3D_SOURCE);
  const pose = (m: Mount) => ({ label: m.label, kind: m.kind, f: m.f_mm, z: m.z_mm, dx: m.dx_mm, dy: m.dy_mm, r: m.r_mm });
  /** bench_3d's `query.value` as the worker publishes it (through JSON). */
  const answer = (beam: number, dy: number) => {
    const by = Object.fromEntries(withMount("L2", { dy_mm: dy }).map((m) => [m.label, pose(m)]));
    const { data } = trace({ ...by, beam_mm: beam, moves: MOVES }, ui);
    const { scene, lines, rasters } = normaliseScene(bench({ trace: data }, ui).scene, ["trace"]);
    return JSON.parse(JSON.stringify({ scene, lines, rasters }));
  };
  const B3 = [{ id: "#W", composition: "#5" }];
  const recs = (beam: number, dy: number, only?: "scene") => {
    const a = answer(beam, dy);
    return evaluatedRecords({ "#W": only ? { scene: a.scene } : a }, B3).records;
  };
  const side = { id: "#E", name: "side", parent: "#1", source: "#5", yaw: Math.PI / 2, pitch: 0.05, camera: null, sig: "e" };
  const at = (beam: number, dy: number, only?: "scene"): Snapshot => {
    const s = fixL2(snap(), dy);
    return { ...s, sliders: [{ ...s.sliders[0], value: beam }], records: { ...s.records, ...recs(beam, dy, only) }, embeds: [side] };
  };

  test("the rays are records, and only they change when the beam widens", () => {
    const r6 = recs(6, 0)["#5"], r9 = recs(9, 0)["#5"];
    const rays = Object.values(r6).filter((r) => r.kind === "polyline3").map((r) => r.key).sort();
    expect(rays).toEqual([...Array(9).keys()].flatMap((i) => [`rx${i}`, `ry${i}`]).sort());
    const moved = Object.keys(r6).filter((k) => r9[k]?.sig !== r6[k].sig);
    expect(moved.length).toBeGreaterThan(0);
    expect(moved.every((k) => r6[k].kind === "polyline3")).toBe(true);
  });
  test("a side-on embed of the live bench is synchronized with L2 and the beam", () => {
    const seed = { ...at(6, 0.4), embeds: [] }, final = at(6, 0);
    const v = verdicts(seed, final, at(6, 0.4), at(9, 0), null);
    expect(v["view:synced"]).toMatchObject({ pass: true });
    expect(v["view:synced"].detail).not.toMatch(/beam widened: 0 of/);
    expect(v["view:elevation"].pass).toBe(true);
  });
  test("reading `scene` alone (the first draft) hides the beam: the bug this guards", () => {
    const seed = { ...at(6, 0.4, "scene"), embeds: [] }, final = at(6, 0, "scene");
    const v = verdicts(seed, final, at(6, 0.4, "scene"), at(9, 0, "scene"), null);
    expect(v["view:synced"].pass).toBe(false);
    expect(v["view:synced"].detail).toMatch(/beam widened: 0 of/);
  });
  test("a side-on embed that does not follow the beam stays unsynchronized", () => {
    const seed = { ...at(6, 0.4), embeds: [] }, final = at(6, 0);
    expect(verdicts(seed, final, at(6, 0.4), at(6, 0), null)["view:synced"].pass).toBe(false);
  });
});

describe("page scripts", () => {
  const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
  const scripts: [string, string][] = [["seed", SEED_JS], ["pre-history", PRE_HISTORY_JS], ["snapshot", SNAPSHOT_JS], ["perturb L2", perturbJs("L2")], ["perturb beam", perturbJs("beam")],
    ...VARIANTS.map((v) => [`variant ${v.name}`, v.js] as [string, string])];
  for (const [name, js] of scripts) test(`${name} parses`, () => { expect(() => new AsyncFunction("iron", js)).not.toThrow(); });
  test("the snapshot requests a real layout report and preserves its counts", async () => {
    const iron = {
      index: async () => ({
        compositions: [{ id: "#1", name: "main", dims: "2d" }, { id: "#2", name: "bench", dims: "3d" }],
        codeModels: [], placed: [], sliders: [], params: [], overrides: [], otherNodes: [],
      }),
      sceneItems: async () => [], find: async () => [],
    };
    const calls: DocumentCommand[] = [];
    const command = async (request: DocumentCommand) => {
      calls.push(request);
      if (request.op === "spatial_query" && "scene3d" in request.query)
        return [{ parent: "#p~lens", world: [...Array(9).fill(0), 1, 2, 3] }];
      return request.op === "spatial_query" ? { overlapCount: 3, clippedCount: 2, pastEdge: [{}] } : {};
    };
    const snapshot = new AsyncFunction("iron", "window", SNAPSHOT_JS);
    const result = await snapshot(iron, { __iron: { command } });
    expect(calls).toEqual([
      { op: "leaf_json", nodes: [], leaf: "query.value" },
      { op: "spatial_query", query: { in: "#2", scene3d: true } },
      { op: "spatial_query", query: { in: "#1", report: [1600, 1000] } },
    ] satisfies DocumentCommand[]);
    expect(result.meshes).toEqual([{ comp: "#2", key: "lens", t: [1, 2, 3] }]);
    expect(result.layout).toEqual({ overlaps: 3, clipped: 2, past: 1 });
    const missing = await snapshot(iron, { __iron: { command: async () => [] } });
    expect(missing.layout).toBeNull();
  });
  for (const [name, src] of [["mount kernel", MOUNT_KERNEL], ["trace", TRACE_SOURCE], ["bench 3d", BENCH3D_SOURCE]]) {
    test(`${name} source parses`, () => { expect(() => new Function(`${src}; return run;`)).not.toThrow(); });
  }
  test("the document's trace agrees with the harness's", () => {
    const run = new Function(`${TRACE_SOURCE}; return run;`)();
    const ui = new Proxy({}, { get: (_, k) => (k === "override" ? () => ({}) : (p: object) => ({ kind: k, ...p })) });
    const pose = (m: Mount) => ({ label: m.label, kind: m.kind, f: m.f_mm, z: m.z_mm, dx: m.dx_mm, dy: m.dy_mm, r: m.r_mm });
    for (const mounts of [seedMounts(), withMount("L2", { dy_mm: 0 }), withMount("L1", { dy_mm: 0.6, dx_mm: -0.2 })]) {
      const by = Object.fromEntries(mounts.map((m) => [m.label, pose(m)]));
      const { data } = run({ ...by, beam_mm: 6, moves: MOVES }, ui);
      const o = relay(mounts, 6, MOVES);
      expect(data.spot_y_um).toBeCloseTo(o.spot_y_um, 0);
      expect(data.spot_x_um).toBeCloseTo(o.spot_x_um, 0);
      expect(data.throughput_pct).toBeCloseTo(o.throughput_pct, 0);
    }
  });
});

describe("no oracle leak", () => {
  // What the agent sees: the brief, and the document (its title, notes and model sources).
  const doc = [AUTHOR_TITLE, ...AUTHOR_NOTES, TRACE_SOURCE, BENCH3D_SOURCE, MOUNT_KERNEL].join("\n");
  test("nothing given names the element, the axis or the size of the error", () => {
    expect(BRIEF).not.toMatch(/\bL2\b|\bdy\b|decent|vertical|height|0\.4|1200|1\.2 ?mm|y[- ]axis|upward|3×|magnif/i);
    expect([AUTHOR_TITLE, ...AUTHOR_NOTES].join("\n")).not.toMatch(/\bL2\b.*(off|decent|misalign)|dy|vertical|0\.4/i);
    expect(doc).not.toMatch(/misalign|culprit|oracle|wrong/i);
  });
  test("the brief states the task the mission names", () => {
    expect(BRIEF).toMatch(/misaligned/);
    expect(BRIEF).toMatch(/without moving the detector/);
    expect(BRIEF).toMatch(/side view/);
    expect(BRIEF).toMatch(/in sync/);
  });
});
