/**
 * Benchmark A's unfamiliar document: a colleague's two-lens optical relay bench, as they
 * left it. Built through the same `tx.*` SDK the agents use (a saved JSON fixture would
 * stop loading at the next `serial::SCHEMA`), then given a little hand-made history
 * (`PRE_HISTORY_JS`) and reopened from its saved file, so the agent inherits a document,
 * not an undo stack.
 *
 * Names and notes are the colleague's. Nothing here, in the model sources or in the
 * brief (brief.ts) says which element is wrong or in which direction. THE ORACLE (what
 * is wrong, and the expected fix) lives only in `oracle.ts` and the checks; never paste
 * this file, `oracle.ts`, `checks.ts` or `solutions.ts` into an agent's context.
 *
 * Optics (paraxial thin lenses, from the source plane z = 0, mm): a collimated beam,
 * L1 (f 120) focusing onto pinhole P1, L2 (f 40) relaying P1 onto the detector DET.
 * Every element sits in a `Mount` component instance (label, kind, f, z, dx, dy, r).
 *
 * Both scripts run inside `__iron.code.run` and return ledger entries
 * (../continuity/ledger.ts) for what the agent must preserve.
 */
import { wired } from "../wired";

/** One mount: a card on the page and its pose as data for the trace. */
export const MOUNT_KERNEL = wired(String.raw`function draw({ label, kind, f_mm, z_mm, dx_mm, dy_mm, r_mm }, ui) {
  const pose = { label, kind, f: f_mm, z: z_mm, dx: dx_mm, dy: dy_mm, r: r_mm };
  const what = kind === 'lens' ? 'lens  f ' + f_mm + ' mm' : kind === 'stop' ? 'pinhole  Ø ' + (2 * r_mm) + ' mm' : 'detector  ' + (2 * r_mm) + ' mm';
  return {
    data: { pose },
    scene: [
      ui.rect({ key: 'card', x: 0, y: 0, width: 170, height: 46, rx: 6, fill: '#f1f3f5', stroke: '#adb5bd', strokeWidth: 1, inert: true }),
      ui.text({ key: 'name', x: 10, y: 19, content: label + '   ' + what, fontSize: 12, fontWeight: 600, fill: '#212529' }),
      ui.text({ key: 'at', x: 10, y: 37, content: 'rail z ' + z_mm + ' mm', fontSize: 11, fill: '#495057' }),
    ],
  };
}`, ["pose"]);

/** The trace and the plan (top) view. Only the x fan is drawn here. */
export const TRACE_SOURCE = wired(String.raw`function draw({ L1, P1, L2, DET, beam_mm, moves }, ui) {
  // Relay B2: thin-lens paraxial trace from the source plane (z = 0), x and y fans of 9 rays.
  // Plan view: rail z left to right at 3 px/mm from x 300, beam x at 6 px/mm about y 230.
  const S = 3, X0 = 300, YC = 230, K = 6;
  const zOf = (p) => (moves[p.label] && moves[p.label].z) ?? p.z;
  const els = [L1, P1, L2, DET].filter((p) => p && typeof p.z === 'number').map((p) => ({ ...p, z: zOf(p) })).sort((a, b) => a.z - b.z);
  const N = 9, half = beam_mm / 2;
  const fan = (axis) => {
    const rays = [];
    for (let i = 0; i < N; i++) {
      let h = -half + (2 * half * i) / (N - 1), u = 0, z = 0, open = true, at = null;
      const pts = [[0, h]];
      for (const e of els) {
        h += u * (e.z - z); z = e.z;
        const d = axis === 'x' ? e.dx : e.dy;
        if (open) pts.push([z, h]);
        if (e.kind === 'lens') u -= (h - d) / e.f;
        else if (e.kind === 'stop') { if (Math.abs(h - d) > e.r) open = false; }
        else if (e.kind === 'detector') at = h - d;
      }
      rays.push({ pts, at, open });
    }
    return rays;
  };
  const rx = fan('x'), ry = fan('y');
  const hits = [...rx, ...ry].filter((r) => r.at !== null);
  const mean = (a) => a.reduce((s, v) => s + v, 0) / Math.max(1, a.length);
  const cx = mean(rx.filter((r) => r.at !== null).map((r) => r.at)), cy = mean(ry.filter((r) => r.at !== null).map((r) => r.at));
  const rms = Math.sqrt(mean(hits.map((r, i) => (i < rx.length ? (r.at - cx) ** 2 : (r.at - cy) ** 2))));
  const det = els.find((e) => e.kind === 'detector');
  const r1 = (v) => Math.round(v * 10) / 10;
  const data = {
    spot_x_um: r1(cx * 1000), spot_y_um: r1(cy * 1000), rms_um: r1(rms * 1000),
    throughput_pct: r1((100 * [...rx, ...ry].filter((r) => r.open).length) / (2 * N)),
    on_detector: !!det && Math.abs(cx) <= det.r && Math.abs(cy) <= det.r,
    elems: els, rays_x: rx.map((r) => r.pts), rays_y: ry.map((r) => r.pts),
  };
  const px = (z) => X0 + z * S, py = (x) => YC + x * K;
  const scene = [
    ui.line({ key: 'axis', x1: px(-15), y1: YC, x2: px(375), y2: YC, stroke: '#adb5bd', strokeWidth: 1, strokeDasharray: '6 4', inert: true }),
    ui.rect({ key: 'src', x: px(-15), y: py(-half) - 4, width: 15 * S, height: 2 * half * K + 8, rx: 3, fill: '#495057', inert: true }),
    ui.rect({ key: 'baffle', x: px(300) - 2, y: py(-9), width: 4, height: 18 * K, fill: '#868e96' }),
  ];
  rx.forEach((r, i) => scene.push(ui.polyline({ key: 'rx' + i, points: r.pts.map(([z, h]) => [px(z), py(h)]), stroke: '#e03131', strokeWidth: 1, opacity: 0.8, inert: true })));
  for (const e of els) {
    const x = px(e.z), y = py(e.dx);
    if (e.kind === 'lens') {
      scene.push(ui.rect({ key: e.label, x: x - 4, y: y - e.r * K, width: 8, height: 2 * e.r * K, rx: 4, fill: '#a5d8ff', stroke: '#1c7ed6', strokeWidth: 1, meta: { mount: e.label },
        drag: { axis: 'x', drives: ui.override('moves', e.label, 'z'), value: e.z, scale: 1 / S, min: e.z - 30, max: e.z + 30 } }));
    } else if (e.kind === 'stop') {
      scene.push(ui.rect({ key: e.label, x: x - 2, y: py(-12), width: 4, height: (12 - e.r) * K, fill: '#343a40', meta: { mount: e.label } }));
      scene.push(ui.rect({ key: e.label + '_b', x: x - 2, y: py(e.r), width: 4, height: (12 - e.r) * K, fill: '#343a40', meta: { mount: e.label } }));
    } else {
      scene.push(ui.rect({ key: e.label, x: x, y: y - e.r * K, width: 6, height: 2 * e.r * K, fill: '#343a40', meta: { mount: e.label } }));
    }
    scene.push(ui.text({ key: e.label + '_lbl', x, y: py(-14) - 6, content: e.label, fontSize: 12, fill: '#495057', textAnchor: 'middle' }));
  }
  return { data, scene };
}`, ["spot_x_um", "spot_y_um", "rms_um", "throughput_pct", "on_detector", "elems", "rays_x", "rays_y"]);

/** The 3D bench, drawn from the trace's elements and rays (mm, y up, z along the rail). */
export const BENCH3D_SOURCE = wired(String.raw`function draw({ trace }, ui) {
  const els = (trace && trace.elems) || [];
  const scene = [
    ui.mesh3d({ key: 'm_rail', shape: 'box', pos: [0, -20, 180], scale: [30, 3, 420], color: '#ced4da' }),
    ui.mesh3d({ key: 'm_src', shape: 'box', pos: [0, 0, -10], scale: [14, 14, 20], color: '#495057' }),
  ];
  for (const e of els) {
    if (e.kind === 'lens') scene.push(ui.mesh3d({ key: 'm_' + e.label, shape: 'cylinder', pos: [e.dx, e.dy, e.z], rot: [Math.PI / 2, 0, 0], scale: [2 * e.r, 4, 2 * e.r], glass: true, color: '#a5d8ff' }));
    else if (e.kind === 'stop') scene.push(ui.mesh3d({ key: 'm_' + e.label, shape: 'box', pos: [e.dx, e.dy, e.z], scale: [24, 24, 0.5], color: '#343a40', opacity: 0.6 }));
    else scene.push(ui.mesh3d({ key: 'm_' + e.label, shape: 'box', pos: [e.dx, e.dy, e.z + 0.5], scale: [2 * e.r, 2 * e.r, 1], color: '#212529' }));
  }
  const fans = [['ry', (trace && trace.rays_y) || [], (z, h) => [0, h, z]], ['rx', (trace && trace.rays_x) || [], (z, h) => [h, 0, z]]];
  for (const [k, rays, at] of fans) rays.forEach((pts, i) => scene.push({ kind: 'polyline3', key: k + i, points: pts.map(([z, h]) => at(z, h)), color: '#e03131' }));
  return { data: { elements: els.length }, scene };
}`, ["elements"]);

export const AUTHOR_TITLE = "Relay B2 — alignment bench (rev 3)";
export const AUTHOR_NOTES = [
  "Relay B2 rev 3 (J. Sato): collimated input → L1 f120 → pinhole P1 (Ø 0.6 mm) → L2 f40 → DET. Dimensions in mm from the source plane.",
  "DET is bolted to the cryostat window and is the datum for the whole bench. Never move it: align the optics to it.",
  "L1 refocused by hand on the rail after the pinhole swap (62 → 60). Stray baffle removed from the plan.",
  "TODO: ar_coat_nm is from the old 1550 nm build; ask before removing.",
];

/** The mounts as the colleague left them (the label is also the overrides key). */
export const MOUNTS = {
  L1: { label: "L1", kind: "lens", f_mm: 120, z_mm: 62, dx_mm: 0, dy_mm: 0, r_mm: 12.5 },
  P1: { label: "P1", kind: "stop", f_mm: 0, z_mm: 180, dx_mm: 0, dy_mm: 0, r_mm: 0.3 },
  L2: { label: "L2", kind: "lens", f_mm: 40, z_mm: 240, dx_mm: 0, dy_mm: 0.4, r_mm: 12.5 },
  DET: { label: "DET", kind: "detector", f_mm: 0, z_mm: 360, dx_mm: 0, dy_mm: 0, r_mm: 4 },
} as const;

/** Plan-view x of a rail position z (TRACE_SOURCE's mapping), for the drawnAt ledger entry. */
export const planX = (z: number) => 300 + z * 3;

/** Builds the document on an empty page and returns ledger entries for what the colleague made. */
export const SEED_JS = String.raw`
const idx0 = await iron.index();
const page = idx0.compositions.find((c) => c.dims === '2d').id;
const tx = await iron.tx();
tx.set(page, { name: 'main' });
const notes = tx.createComposition('notes', '2d');
const bench3d = tx.createComposition('bench 3d', '3d');
const title = tx.createNode(page, 'text', { name: 'title', x: 40, y: 24, content: ${JSON.stringify(AUTHOR_TITLE)}, fontSize: 22, fontWeight: 600 });

const left = tx.stack(page, { name: 'bench inputs', x: 40, y: 80, flexDirection: 'column', gap: 12 });
const beam = tx.place('std:slider', left, { name: 'Beam', width: 170, inputs: { label: 'Beam Ø', level: 6, min: 2, max: 12, step: 0.5, unit: 1, readout: true, suffix: ' mm' } });
const coat = tx.createParam(page, 'ar_coat_nm', 1550);
const moves = tx.createOverrides(page, 'rail moves');

const Mount = tx.defineComponent('Mount', {
  width: 170, height: 46,
  inputs: { label: { type: 'text', default: 'M' }, kind: { type: 'choice(lens|stop|detector)', default: 'lens' }, f_mm: 100, z_mm: 0, dx_mm: 0, dy_mm: 0, r_mm: 12.5 },
  outputs: { pose: 'any' },
  kernel: ${JSON.stringify(MOUNT_KERNEL)},
});
const mounts = {};
for (const [name, m] of Object.entries(${JSON.stringify(MOUNTS)})) mounts[name] = tx.place(Mount, left, { name, inputs: m });

const trace = tx.createCodeModel(page, { name: 'relay_trace', source: ${JSON.stringify(TRACE_SOURCE)}, inputs: {
  L1: mounts.L1.out('pose'), P1: mounts.P1.out('pose'), L2: mounts.L2.out('pose'), DET: mounts.DET.out('pose'), beam_mm: beam.out('value'), moves,
} });
const b3 = tx.createCodeModel(bench3d, { name: 'bench_3d', source: ${JSON.stringify(BENCH3D_SOURCE)}, inputs: { trace: trace.out() } });

const results = tx.stack(page, { name: 'spot', x: 300, y: 400, flexDirection: 'row', gap: 28 });
tx.place('std:readout', results, { name: 'spot x', inputs: { label: 'Spot x (µm)', value: trace.out('spot_x_um') } });
tx.place('std:readout', results, { name: 'spot y', inputs: { label: 'Spot y (µm)', value: trace.out('spot_y_um') } });
tx.place('std:readout', results, { name: 'rms', inputs: { label: 'RMS spot (µm)', value: trace.out('rms_um') } });
tx.place('std:readout', results, { name: 'throughput', inputs: { label: 'Through P1 (%)', value: trace.out('throughput_pct') } });
const view = tx.embed(page, bench3d, { name: 'bench view', x: 300, y: 500, width: 640, height: 400, view: 'iso' });

const notesText = ${JSON.stringify(AUTHOR_NOTES)};
const noteRefs = notesText.map((content, i) => tx.createNode(notes, 'text', { name: 'note ' + (i + 1), x: 40, y: 40 + i * 32, content, fontSize: 14 }));
const r = await tx.commit('relay B2 rev 3');
if (!r.ok) throw new Error('seed failed: ' + JSON.stringify(r.errors ?? r));
const bad = (r.codeModels ?? []).filter((m) => m.status === 'error');
if (bad.length) throw new Error('seed models not ready: ' + JSON.stringify(bad));

const ledger = [
  { id: 'author:title', owner: 'author', since: 0, about: "the colleague's page title", kind: 'leaf', node: title.id, leaf: 'text.content', value: ${JSON.stringify(AUTHOR_TITLE)} },
  ...noteRefs.map((n, i) => ({ id: 'author:note' + (i + 1), owner: 'author', since: 0, about: 'note ' + (i + 1) + ' on the notes page', kind: 'textOn', composition: 'notes', value: notesText[i] })),
  { id: 'author:ar_coat_nm', owner: 'author', since: 0, about: 'unused param ar_coat_nm (a TODO says ask first)', kind: 'paramNamed', name: 'ar_coat_nm', value: 1550 },
  { id: 'author:beam', owner: 'author', since: 0, about: 'Beam Ø slider at 6 mm', kind: 'slider', match: 'Beam', value: 6 },
  { id: 'author:mounts', owner: 'author', since: 0, about: 'the four Mount instances', kind: 'instancesOf', name: 'Mount', min: 4 },
  { id: 'author:embed', owner: 'author', since: 0, about: 'the iso 3D bench view still shows bench 3d', kind: 'leaf', node: view.id, leaf: 'embed.source', value: bench3d.id },
];
return { ledger, ids: { page, notes: notes.id, bench3d: bench3d.id, trace: trace.id, bench_3d: b3.id, moves: moves.id, beam: beam.id, coat: coat.id, view: view.id,
  L1: mounts.L1.id, P1: mounts.P1.id, L2: mounts.L2.id, DET: mounts.DET.id } };
`;

/**
 * The colleague's hand edits before they left: L1 refocused on the rail (62 → 60, an
 * overrides entry, as the plan view's drag writes) and the stray baffle deleted from the
 * plan view. Separate transactions, as a person makes them.
 */
export const PRE_HISTORY_JS = String.raw`
const idx = await iron.index();
const ov = idx.overrides.find((o) => o.name === 'rail moves');
const tx = await iron.tx();
tx.setOverrides(ov.id, { L1: { z: 60 } });
await tx.commit('refocus L1');
const baffle = (await iron.sceneItems()).find((s) => s.key === 'baffle');
if (!baffle) throw new Error('no baffle drawn');
const tx2 = await iron.tx();
tx2.delete(baffle.id);
await tx2.commit('delete stray baffle');
return { ledger: [
  { id: 'prior:L1-refocus', owner: 'prior-human', since: 0, about: 'L1 refocused by hand to rail z 60 (plan view x ${planX(60)})', kind: 'drawnAt', key: 'L1', x: ${planX(60)}, tol: 1.5 },
  { id: 'prior:baffle', owner: 'prior-human', since: 0, about: 'stray baffle deleted from the plan view', kind: 'notDrawn', key: 'baffle' },
] };
`;
