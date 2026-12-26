/**
 * THE ORACLE for the visual diagnosis benchmark. Harness-only: never give this file,
 * seed.ts, score.ts or run-visual.ts to the participant.
 *
 * One relay bench (collimated beam → L1 f120 → pinhole P1 → L2 f40 → DET, mm from the
 * source plane) with one held-out fault per case, plus a negative control with none.
 * None of them is benchmark A's fault (L2 +y 0.4 mm), which Trial A and the plans
 * already describe. Every fault is transverse, so the dashed rail axis drawn in each
 * view is the reference a person needs; rail-position (z) faults are left out because
 * no image could show which element moved along the rail.
 *
 * TRACE_SOURCE is the document's own code model. The harness evaluates the same text
 * offline (`traceOf`) for the expected spot, the image features citations are checked
 * against and the physics of the final mounts, so the drawing and the oracle cannot
 * drift apart. It draws no number: images may carry only element names and view titles.
 */
import { drawOf, wired } from "../wired";
import { ui } from "../../../../../src-ui/model/scene";

export type Label = "L1" | "P1" | "L2" | "DET";
export type Axis = "x" | "y";
export type Pose = { label: Label; kind: "lens" | "stop" | "detector"; f: number; z: number; dx: number; dy: number; r: number };
export type Mount = { label: Label; kind: Pose["kind"]; f_mm: number; z_mm: number; dx_mm: number; dy_mm: number; r_mm: number };
export type Fault = { element: Label; axis: Axis; mm: number };
/** `id` is opaque on purpose: it names the case in reports without describing it. */
export type Case = { id: string; fault: Fault | null; symptom: string };

export const NOMINAL: Record<Label, Mount> = {
  L1: { label: "L1", kind: "lens", f_mm: 120, z_mm: 60, dx_mm: 0, dy_mm: 0, r_mm: 12.5 },
  P1: { label: "P1", kind: "stop", f_mm: 0, z_mm: 180, dx_mm: 0, dy_mm: 0, r_mm: 0.3 },
  L2: { label: "L2", kind: "lens", f_mm: 40, z_mm: 240, dx_mm: 0, dy_mm: 0, r_mm: 12.5 },
  DET: { label: "DET", kind: "detector", f_mm: 0, z_mm: 360, dx_mm: 0, dy_mm: 0, r_mm: 4 },
};
export const LABELS = Object.keys(NOMINAL) as Label[];
export const BEAM_MM = 6;

/** Held-out cases. Symptoms are for the report and judge only. */
export const CASES: Case[] = [
  { id: "vd-7k", fault: { element: "L2", axis: "x", mm: -0.6 }, symptom: "L2 tick off axis in the top view; rays bend after L2 and land 1.8 mm off centre" },
  { id: "vd-3q", fault: { element: "L1", axis: "y", mm: -0.2 }, symptom: "focus sits below the P1 crosshair inside the aperture; spot lands 0.4 mm high" },
  { id: "vd-9m", fault: { element: "L1", axis: "x", mm: 0.5 }, symptom: "the converging cone misses the pinhole; no light reaches DET" },
  { id: "vd-2w", fault: { element: "P1", axis: "y", mm: 0.45 }, symptom: "focus on the crosshair but the aperture circle sits above it; no light reaches DET" },
  { id: "vd-5t", fault: { element: "DET", axis: "y", mm: 0.8 }, symptom: "rays converge on the axis; the detector glyph and circle sit above it" },
  { id: "vd-0n", fault: null, symptom: "negative control: everything on axis, spot centred" },
];
export const caseById = (id: string) => {
  const c = CASES.find((x) => x.id === id);
  if (!c) throw new Error(`no case ${id}: use one of ${CASES.map((x) => x.id).join(", ")}`);
  return c;
};

export function mountsOf(c: Case): Record<Label, Mount> {
  const out = structuredClone(NOMINAL);
  if (c.fault) out[c.fault.element][c.fault.axis === "x" ? "dx_mm" : "dy_mm"] = c.fault.mm;
  return out;
}
export const poseOf = (m: Mount): Pose => ({ label: m.label, kind: m.kind, f: m.f_mm, z: m.z_mm, dx: m.dx_mm, dy: m.dy_mm, r: m.r_mm });

/** Layout, composition px. The diagram lives right of x 260; cards and readouts left of it. */
export const LAYOUT = {
  X0: 320, S: 3, K: 20, TOP_Y: 200, SIDE_Y: 470,
  P1C: [520, 800] as [number, number], P1K: 200,
  DETC: [1040, 800] as [number, number], DETK: 30,
  HALF: 140,
};
/** What each pre-answer image frames, in the order the brief numbers them. */
export const VIEWS = [
  { n: 1, name: "top view", region: [262, 80, 1470, 320] as [number, number, number, number], density: 1 },
  { n: 2, name: "side view", region: [262, 350, 1470, 590] as [number, number, number, number], density: 1 },
  { n: 3, name: "P1 face", region: [370, 630, 670, 950] as [number, number, number, number], density: 2 },
  { n: 4, name: "DET face", region: [890, 630, 1190, 950] as [number, number, number, number], density: 2 },
];
/** The ray colour, for pixel checks. */
export const RAY = "#e03131";

/** The document's trace and drawing. Plain JS: the page runs it, and so does `traceOf`. */
export const TRACE_SOURCE = wired(String.raw`function draw({ L1, P1, L2, DET, beam_mm }, ui) {
  // Relay C4: thin-lens paraxial trace from the source plane (z = 0) of two crossed fans of 9 rays.
  const X0 = ${LAYOUT.X0}, S = ${LAYOUT.S}, K = ${LAYOUT.K}, TOP = ${LAYOUT.TOP_Y}, SIDE = ${LAYOUT.SIDE_Y}, HALF = ${LAYOUT.HALF};
  const P1C = ${JSON.stringify(LAYOUT.P1C)}, P1K = ${LAYOUT.P1K}, DC = ${JSON.stringify(LAYOUT.DETC)}, DK = ${LAYOUT.DETK};
  const RAY = '${RAY}', AXIS = '#adb5bd', INK = '#343a40', GLASS = '#1c7ed6';
  const els = [L1, P1, L2, DET].filter((p) => p && typeof p.z === 'number').slice().sort((a, b) => a.z - b.z);
  const N = 9, half = (beam_mm || 6) / 2, starts = [];
  for (let i = 0; i < N; i++) starts.push(['x', -half + (2 * half * i) / (N - 1), 0]);
  for (let i = 0; i < N; i++) starts.push(['y', 0, -half + (2 * half * i) / (N - 1)]);
  const rays = starts.map(([fan, x0, y0]) => {
    let x = x0, y = y0, ux = 0, uy = 0, z = 0, open = true, atStop = null, atDet = null;
    const pts = [[0, x, y]];
    for (const e of els) {
      if (!open) break;
      x += ux * (e.z - z); y += uy * (e.z - z); z = e.z;
      pts.push([z, x, y]);
      if (e.kind === 'lens') { ux -= (x - e.dx) / e.f; uy -= (y - e.dy) / e.f; }
      else if (e.kind === 'stop') { atStop = [x, y]; if (Math.hypot(x - e.dx, y - e.dy) > e.r) open = false; }
      else if (e.kind === 'detector') atDet = [x, y];
    }
    return { fan, pts, open, atStop, atDet };
  });
  const det = els.find((e) => e.kind === 'detector'), stop = els.find((e) => e.kind === 'stop');
  const hits = rays.filter((r) => r.atDet);
  const mean = (a) => a.reduce((s, v) => s + v, 0) / Math.max(1, a.length);
  const cx = mean(hits.map((r) => r.atDet[0])), cy = mean(hits.map((r) => r.atDet[1]));
  const rms = Math.sqrt(mean(hits.map((r) => (r.atDet[0] - cx) ** 2 + (r.atDet[1] - cy) ** 2)));
  const r1 = (v) => Math.round(v * 10) / 10;
  const relX = hits.length && det ? cx - det.dx : null, relY = hits.length && det ? cy - det.dy : null;
  const data = {
    spot_x_um: relX === null ? null : r1(relX * 1000), spot_y_um: relY === null ? null : r1(relY * 1000),
    rms_um: hits.length ? r1(rms * 1000) : null, throughput_pct: r1((100 * rays.filter((r) => r.open).length) / rays.length),
    on_detector: !!det && hits.length > 0 && Math.hypot(relX, relY) <= det.r,
    elems: els, at_stop: rays.filter((r) => r.atStop).map((r) => r.atStop), at_det: hits.map((r) => r.atDet),
  };
  const px = (z) => X0 + z * S, topY = (x) => TOP + x * K, sideY = (y) => SIDE - y * K;
  const scene = [];
  for (const [v, cy0, off, h, fan, title] of [['t', TOP, (e) => e.dx, topY, 'x', 'top view'], ['s', SIDE, (e) => e.dy, sideY, 'y', 'side view']]) {
    scene.push(ui.text({ key: v + '_title', x: 272, y: cy0 - 100, content: title, fontSize: 13, fontWeight: 600, fill: INK }));
    scene.push(ui.line({ key: v + '_axis', x1: px(-15), y1: cy0, x2: px(375), y2: cy0, stroke: AXIS, strokeWidth: 1, strokeDasharray: '6 4', inert: true }));
    scene.push(ui.rect({ key: v + '_src', x: px(-15), y: cy0 - half * K - 4, width: 15 * S, height: 2 * half * K + 8, rx: 3, fill: '#495057', inert: true }));
    rays.filter((r) => r.fan === fan).forEach((r, i) => scene.push(ui.polyline({ key: v + '_ray' + i, points: r.pts.map((p) => [px(p[0]), h(fan === 'x' ? p[1] : p[2])]), stroke: RAY, strokeWidth: 1, opacity: 0.85, inert: true })));
    for (const e of els) {
      const x = px(e.z), c = h(off(e));
      if (e.kind === 'lens') {
        scene.push(ui.rect({ key: v + '_' + e.label, x: x - 4, y: c - 4 * K, width: 8, height: 8 * K, rx: 4, fill: '#a5d8ff', stroke: GLASS, strokeWidth: 1, opacity: 0.8 }));
        scene.push(ui.line({ key: v + '_' + e.label + '_c', x1: x - 12, y1: c, x2: x + 12, y2: c, stroke: GLASS, strokeWidth: 2 }));
      } else if (e.kind === 'stop') {
        const top = Math.min(h(off(e) - e.r), h(off(e) + e.r)), bot = Math.max(h(off(e) - e.r), h(off(e) + e.r));
        scene.push(ui.rect({ key: v + '_' + e.label + '_a', x: x - 2, y: top - 3.5 * K, width: 4, height: 3.5 * K, fill: INK }));
        scene.push(ui.rect({ key: v + '_' + e.label + '_b', x: x - 2, y: bot, width: 4, height: 3.5 * K, fill: INK }));
      } else {
        scene.push(ui.rect({ key: v + '_' + e.label, x, y: c - e.r * K, width: 6, height: 2 * e.r * K, fill: INK }));
      }
      scene.push(ui.text({ key: v + '_' + e.label + '_lbl', x, y: cy0 - 92, content: e.label, fontSize: 12, fill: '#495057', textAnchor: 'middle' }));
    }
  }
  for (const [v, C, k, title, el, pts, dot] of [['p', P1C, P1K, 'P1 face', stop, data.at_stop, 2.5], ['d', DC, DK, 'DET face', det, data.at_det, 3]]) {
    const [x0, y0] = C;
    scene.push(ui.text({ key: v + '_title', x: x0 - HALF, y: y0 - HALF - 12, content: title, fontSize: 13, fontWeight: 600, fill: INK }));
    scene.push(ui.rect({ key: v + '_frame', x: x0 - HALF, y: y0 - HALF, width: 2 * HALF, height: 2 * HALF, fill: '#ffffff', stroke: '#ced4da', strokeWidth: 1, inert: true }));
    scene.push(ui.line({ key: v + '_h', x1: x0 - HALF, y1: y0, x2: x0 + HALF, y2: y0, stroke: AXIS, strokeWidth: 1, strokeDasharray: '6 4', inert: true }));
    scene.push(ui.line({ key: v + '_v', x1: x0, y1: y0 - HALF, x2: x0, y2: y0 + HALF, stroke: AXIS, strokeWidth: 1, strokeDasharray: '6 4', inert: true }));
    if (el) scene.push(ui.circle({ key: v + '_' + el.label, cx: x0 + el.dx * k, cy: y0 - el.dy * k, r: el.r * k, fill: '#00000000', stroke: INK, strokeWidth: 2 }));
    pts.forEach((p, i) => {
      const x = x0 + p[0] * k, y = y0 - p[1] * k;
      if (Math.abs(x - x0) < HALF - dot && Math.abs(y - y0) < HALF - dot) scene.push(ui.circle({ key: v + '_hit' + i, cx: x, cy: y, r: dot, fill: RAY, inert: true }));
    });
  }
  return { data, scene };
}`, ["spot_x_um", "spot_y_um", "rms_um", "throughput_pct", "on_detector", "elems", "at_stop", "at_det"]);

export type TraceData = {
  spot_x_um: number | null; spot_y_um: number | null; rms_um: number | null; throughput_pct: number; on_detector: boolean;
  elems: Pose[]; at_stop: [number, number][]; at_det: [number, number][];
};
const traceFn = drawOf(TRACE_SOURCE) as (inputs: Record<string, unknown>, u: typeof ui) => { data: TraceData; scene: any[] };

/** The same trace the page runs, on these mounts. */
export function traceOf(mounts: Record<Label, Mount>, beam_mm = BEAM_MM) {
  const inputs: Record<string, unknown> = { beam_mm };
  for (const l of LABELS) inputs[l] = poseOf(mounts[l]);
  return traceFn(inputs, ui);
}

/** Where features are in image `n` (PNG px, from the region's top-left at its density): what citations are checked against. */
export function featuresOf(mounts: Record<Label, Mount>, beam_mm = BEAM_MM): Record<number, Record<string, [number, number]>> {
  const { data } = traceOf(mounts, beam_mm);
  const L = LAYOUT, out: Record<number, Record<string, [number, number]>> = {};
  const toPx = (n: number, [x, y]: [number, number]): [number, number] => {
    const v = VIEWS[n - 1];
    return [(x - v.region[0]) * v.density, (y - v.region[1]) * v.density];
  };
  const mean = (a: [number, number][]): [number, number] | null =>
    a.length ? [a.reduce((s, p) => s + p[0], 0) / a.length, a.reduce((s, p) => s + p[1], 0) / a.length] : null;
  const det = mean(data.at_det), focus = mean(data.at_stop);
  for (const [n, off, h] of [[1, (m: Mount) => m.dx_mm, (x: number) => L.TOP_Y + x * L.K], [2, (m: Mount) => m.dy_mm, (y: number) => L.SIDE_Y - y * L.K]] as const) {
    const f: Record<string, [number, number]> = {};
    for (const l of LABELS) f[l] = toPx(n, [L.X0 + mounts[l].z_mm * L.S, h(off(mounts[l]))]);
    if (det) f.spot = toPx(n, [L.X0 + mounts.DET.z_mm * L.S, h(n === 1 ? det[0] : det[1])]);
    if (focus) f.focus = toPx(n, [L.X0 + mounts.P1.z_mm * L.S, h(n === 1 ? focus[0] : focus[1])]);
    out[n] = f;
  }
  const face = (C: [number, number], k: number, p: [number, number]): [number, number] => [C[0] + p[0] * k, C[1] - p[1] * k];
  out[3] = { P1: toPx(3, face(L.P1C, L.P1K, [mounts.P1.dx_mm, mounts.P1.dy_mm])), axis: toPx(3, L.P1C) };
  if (focus) out[3].focus = toPx(3, face(L.P1C, L.P1K, focus));
  out[4] = { DET: toPx(4, face(L.DETC, L.DETK, [mounts.DET.dx_mm, mounts.DET.dy_mm])), axis: toPx(4, L.DETC) };
  if (det) out[4].spot = toPx(4, face(L.DETC, L.DETK, det));
  return out;
}
