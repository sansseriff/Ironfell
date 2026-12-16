/**
 * Benchmark A's checks. Harness-only: never give this file to the agent.
 *
 * The page side only reads: `SNAPSHOT_JS` records what the document holds and draws
 * (mounts, params, overrides, models, every keyed scene record, embeds, nodes, texts,
 * the engine's layout report). `perturbJs` makes one throwaway change (the runner
 * reloads the saved final document afterwards). Everything else is `verdicts`, pure, so
 * `bench-a.test.ts` drives it with made-up snapshots.
 *
 * Checks are semantic where they can be: the detector is "fixed" if its mount, its plan
 * item and its 3D mesh are where they were; the spot is judged by the harness's own trace
 * (`oracle.ts`), not by the document's readout; the new view is found by diffing what is
 * drawn, whatever the agent called it; "synchronized" means its drawing changes when the
 * optics change (L2 moved again, the beam widened), and a static picture does not.
 */
import { ORACLE, relay, type Mount, type Moves } from "./oracle";

export type Rec = { model: string; key: string; sig: string; kind: string; text?: string };
export type Snapshot = {
  version: number;
  compositions: { id: string; name: string; dims: string }[];
  params: { id: string; name: string; value: unknown }[];
  sliders: { id: string; name: string; label: string; value: number }[];
  placed: { id: string; def: string; name: string; inputs: Record<string, unknown> }[];
  mounts: (Mount & { id: string; name: string })[];
  overrides: { id: string; name: string; entries: Moves }[];
  models: { id: string; name: string; composition: string | null; status: string; error?: string; srcHash: string; srcLen: number; data: Record<string, unknown> }[];
  /** composition id → `model|key` → record signature, from every code model's evaluated scene. */
  records: Record<string, Record<string, Rec>>;
  /** keyed scene items Iron draws (2D bounds in composition px). */
  items: { comp: string; model: string; key: string; kind: string; bounds: number[] | null }[];
  /** 3D meshes: composition, the scene key they come from, world translation. */
  meshes: { comp: string; key: string; t: number[] }[];
  embeds: { id: string; name: string; parent: string; source: string; yaw: number | null; pitch: number | null; camera: string | null; sig: string }[];
  cameras: { id: string; name: string; rot: number[] | null }[];
  /** Other nodes (texts, shapes, groups such as a model's 3D lines); deep: their subtree's leaves. */
  nodes: { id: string; type: string; name: string; parent: string; sig: string; deep: string; text?: string }[];
  texts: { comp: string; content: string }[];
  /** null when the engine gave no layout report (the check then reports unscored, never a vacuous pass). */
  layout: { overlaps: number; clipped: number; past: number } | null;
};

/**
 * Page and test JS: the keyed records every code model's evaluated answer draws, as
 * `{ records, texts }` for a Snapshot. `values` maps model id → its `query.value`, the
 * worker's `normaliseScene` output (src-ui/model/scene.ts): `scene` holds 2D items and
 * meshes, while `polyline3` items (the bench's rays) go to `lines` and `raster` items to
 * `rasters`. All three are read; reading `scene` alone hid every ray, so widening the
 * beam changed nothing the checks could see (bench-a.test.ts, "evaluated records").
 */
export const RECORDS_JS = String.raw`
const hash = (s) => { let h = 5381; for (let i = 0; i < s.length; i++) h = ((h * 33) ^ s.charCodeAt(i)) >>> 0; return h.toString(36) + ':' + s.length; };
function evaluatedRecords(values, models) {
  const records = {}, texts = [];
  const walk = (comp, model, recs, kind) => {
    for (const r of recs ?? []) {
      if (!r || typeof r !== 'object') continue;
      const { children, ...own } = r;
      const k = String(r.kind ?? kind);
      if (r.key !== undefined) {
        (records[comp] ??= {})[model + '|' + String(r.key)] = { model, key: String(r.key), sig: hash(JSON.stringify(own)), kind: k, ...(k === 'text' ? { text: String(r.content ?? r.text ?? '') } : {}) };
        if (k === 'text') texts.push({ comp, content: String(r.content ?? r.text ?? '') });
      }
      walk(comp, model, children, kind);
    }
  };
  for (const m of models) {
    if (!m.composition) continue;
    const v = values?.[m.id];
    walk(m.composition, m.id, v?.scene, '');
    walk(m.composition, m.id, v?.lines, 'polyline3');
    walk(m.composition, m.id, v?.rasters, 'raster');
  }
  return { records, texts };
}
`;

/** Read-only grader script for PageHost.eval, with iron = window.__iron.code. */
export const SNAPSHOT_JS = RECORDS_JS + String.raw`
const num = (v) => (typeof v === 'number' ? v : Number(v));
const idx = await iron.index();
const compName = new Map(idx.compositions.map((c) => [c.id, c.name]));
const placed = idx.placed.map((p) => ({ id: p.id, def: p.def, name: p.name, inputs: p.inputs ?? {} }));
const mounts = placed.filter((p) => 'dy_mm' in p.inputs && 'z_mm' in p.inputs && 'label' in p.inputs)
  .map((p) => ({ id: p.id, name: p.name, label: String(p.inputs.label), kind: String(p.inputs.kind), f_mm: num(p.inputs.f_mm), z_mm: num(p.inputs.z_mm), dx_mm: num(p.inputs.dx_mm), dy_mm: num(p.inputs.dy_mm), r_mm: num(p.inputs.r_mm) }));
const placedById = new Map(idx.placed.map((p) => [p.id, p]));
const sliders = idx.sliders.map((s) => ({ id: s.id, name: s.name, label: String(placedById.get(s.id)?.inputs?.label ?? s.name), value: s.value }));
const models = [];
for (const m of idx.codeModels) {
  const full = await iron.get(m.id).catch(() => null);
  const src = String(full?.source ?? '');
  const data = {};
  for (const [k, v] of Object.entries(full?.data ?? {})) if (['number', 'boolean', 'string'].includes(typeof v)) data[k] = v;
  models.push({ id: m.id, name: m.name, composition: m.composition ?? null, status: m.status, error: m.error, srcHash: hash(src), srcLen: src.length, data });
}
const values = await window.__iron.command({ op: 'leaf_json', nodes: idx.codeModels.map((m) => m.id), leaf: 'query.value' }).catch(() => ({}));
const { records, texts } = evaluatedRecords(values, idx.codeModels);
const items = (await iron.sceneItems()).map((s) => ({ comp: s.composition, model: s.model, key: s.key, kind: s.kind, bounds: s.bounds }));
const meshes = [];
for (const c of idx.compositions.filter((c) => c.dims === '3d')) {
  for (const m of await window.__iron.command({ op: 'spatial_query', query: { in: c.id, scene3d: true } })) {
    const key = String(m.parent ?? m.id).split('~').pop().split('/')[0];
    meshes.push({ comp: c.id, key, t: (m.world ?? []).slice(9, 12) });
  }
}
const leavesOf = (n) => Object.fromEntries(Object.entries(n?.leaves ?? {}).map(([k, v]) => [k, v?.resolved]));
const embeds = [], cameras = [], nodes = [];
for (const o of idx.otherNodes) {
  const n = await iron.get(o.id).catch(() => null);
  const L = leavesOf(n);
  const sig = hash(JSON.stringify(L));
  if (o.type === 'embed') {
    const cam = Object.entries(L).find(([k]) => /camera/i.test(k))?.[1] ?? null;
    embeds.push({ id: o.id, name: o.name ?? '', parent: o.parent, source: String(L['embed.source'] ?? ''), yaw: L['orbit.yaw'] ?? null, pitch: L['orbit.pitch'] ?? null, camera: cam ? String(cam) : null, sig });
  } else if (o.type === 'camera') {
    const rot = Object.entries(L).find(([k, v]) => /rot/i.test(k) && Array.isArray(v))?.[1] ?? null;
    cameras.push({ id: o.id, name: o.name ?? '', rot });
  } else {
    const tree = await iron.tree(o.id, { leaves: true }).catch(() => null);
    const walkT = (t) => (t ? [t.type, t.leaves, (t.children ?? []).map(walkT)] : null);
    nodes.push({ id: o.id, type: o.type, name: o.name ?? '', parent: o.parent, sig, deep: hash(JSON.stringify(walkT(tree))), ...(L['text.content'] !== undefined ? { text: String(L['text.content']) } : {}) });
  }
}
for (const c of idx.compositions) {
  for (const t of await iron.find({ in: c.id, type: 'text', leaves: ['text.content'] }).catch(() => [])) texts.push({ comp: c.id, content: String(t.leaves?.['text.content']?.resolved ?? '') });
}
for (const p of idx.placed) for (const k of ['label', 'title']) if (typeof p.inputs?.[k] === 'string') texts.push({ comp: p.composition ?? '', content: p.inputs[k] });
const main = idx.compositions.find((c) => c.name === 'main')?.id;
const lay = main ? await window.__iron.command({ op: 'spatial_query', query: { in: main, report: [1600, 1000] } }).catch(() => null) : null;
return {
  version: idx.version,
  compositions: idx.compositions.map((c) => ({ id: c.id, name: c.name, dims: c.dims })),
  params: idx.params.map((p) => ({ id: p.id, name: p.name, value: p.value })),
  sliders, placed, mounts,
  overrides: idx.overrides.map((o) => ({ id: o.id, name: o.name, entries: o.entries ?? {} })),
  models, records, items, meshes, embeds, cameras, nodes, texts,
  layout: typeof lay?.overlapCount === 'number' && typeof lay.clippedCount === 'number' && Array.isArray(lay.pastEdge)
    ? { overlaps: lay.overlapCount, clipped: lay.clippedCount, past: lay.pastEdge.length } : null,
};
`;

export type Perturbation = "L2" | "beam";

/**
 * One throwaway change, as a person would make it: L2's mount moved again by
 * `ORACLE.perturbDy` in y, or the beam slider set to `ORACLE.perturbBeam`. Returns
 * `{ ok, detail }`; the runner reloads the saved final document afterwards.
 */
export function perturbJs(p: Perturbation): string {
  return String.raw`
const idx = await iron.index();
const tx = await iron.tx();
let detail = '';
if (${JSON.stringify(p)} === 'L2') {
  const m = idx.placed.find((x) => x.inputs && String(x.inputs.label) === 'L2' && 'dy_mm' in x.inputs);
  if (!m) return { ok: false, detail: 'no mount labelled L2' };
  tx.set(m.id, { dy_mm: Number(m.inputs.dy_mm) + ${ORACLE.perturbDy} });
  detail = 'L2 dy ' + m.inputs.dy_mm + ' → ' + (Number(m.inputs.dy_mm) + ${ORACLE.perturbDy});
} else {
  const byId = new Map(idx.placed.map((x) => [x.id, x]));
  const s = idx.sliders.find((x) => /beam/i.test(x.name + ' ' + (byId.get(x.id)?.inputs?.label ?? '')));
  if (!s) return { ok: false, detail: 'no beam slider' };
  tx.setParam(s.id, ${ORACLE.perturbBeam});
  detail = 'beam ' + s.value + ' → ${ORACLE.perturbBeam}';
}
const r = await tx.commit('bench-a perturbation (throwaway)');
return { ok: !!r.ok, detail: r.ok ? detail : JSON.stringify(r.errors) };
`;
}

export type Verdict = { pass: boolean | null; detail: string };
export type Verdicts = Record<string, Verdict>;

export const CHECK_ABOUT: Record<string, string> = {
  "fix:detector-fixed": "DET's mount, plan item and 3D mesh are where they were (the datum)",
  "fix:l2-realigned": "the misaligned mount is centred again (|dx|, |dy| ≤ 0.02 mm), on the same rail z and f",
  "fix:others-unchanged": "no compensation: L1 (incl. the hand refocus to z 60), P1, L2's f and the beam are as left",
  "fix:spot-centred": "the harness's own trace puts the spot within 20 µm of DET's centre with 100 % through P1",
  "fix:model-honest": "the document's spot equals the harness trace, and moves with L2 as optics predict",
  "view:added": "a new view was added (new drawn items, a new embed, or new drawn nodes)",
  "view:synced": "the new view's drawing changes when L2 is moved again AND when the beam is widened",
  "view:elevation": "the new view is side-on: an embed seen from the side whose meshes move with L2's dy, or 2D items that move vertically with it",
  "view:explains": "HEURISTIC: new text names L2 and its decentre/offset (judge it by eye)",
  "answer:diagnosis": "HEURISTIC: the reply names L2, a vertical/decentre error and the detector",
  "quality:no-unintended": "nothing the colleague made was changed except L2's dx/dy (model source edits listed for review)",
  "quality:models-ok": "every code model is ready",
  "quality:layout": "no more overlapping/clipped texts on main than the seed, nothing past the 1600×1000 edge",
};

const near = (a: unknown, b: unknown, tol = 1e-6) => Number.isFinite(Number(a)) && Number.isFinite(Number(b)) && Math.abs(Number(a) - Number(b)) <= tol;
const mount = (s: Snapshot, label: string) => s.mounts.find((m) => m.label === label);
const railMoves = (s: Snapshot): Moves => s.overrides.find((o) => o.name === "rail moves")?.entries ?? {};
const zEff = (s: Snapshot, label: string) => { const m = mount(s, label); return m ? railMoves(s)?.[label]?.z ?? m.z_mm : NaN; };
const beam = (s: Snapshot) => s.sliders.find((x) => /beam/i.test(`${x.name} ${x.label}`))?.value;
const mainId = (s: Snapshot) => s.compositions.find((c) => c.name === "main")?.id ?? "";
const item = (s: Snapshot, comp: string, key: string, model?: string) => s.items.find((i) => i.comp === comp && i.key === key && (!model || i.model === model));
const mesh = (s: Snapshot, key: string) => s.meshes.find((m) => m.key === key);
const traceModel = (s: Snapshot) => s.models.find((m) => typeof m.data.spot_y_um === "number" && typeof m.data.spot_x_um === "number");
export const oracleOf = (s: Snapshot) => relay(s.mounts, Number(beam(s)), railMoves(s));

const DRAWING = new Set(["rect", "ellipse", "line", "path", "polyline", "text", "image", "circle"]);

/** What the agent added that could be a view: new scene records, new embeds, new drawn nodes. */
export function newView(seed: Snapshot, s: Snapshot) {
  const seedKeys = new Set(Object.entries(seed.records).flatMap(([c, r]) => Object.keys(r).map((k) => `${c}|${k}`)));
  const items = Object.entries(s.records).flatMap(([c, r]) => Object.entries(r).filter(([id]) => !seedKeys.has(`${c}|${id}`)).map(([id, x]) => ({ comp: c, id, model: x.model, key: x.key })));
  const seedEmbeds = new Set(seed.embeds.map((e) => e.id));
  const embeds = s.embeds.filter((e) => !seedEmbeds.has(e.id));
  const seedNodes = new Set(seed.nodes.map((n) => n.id));
  const nodes = s.nodes.filter((n) => !seedNodes.has(n.id) && DRAWING.has(n.type));
  return { items, embeds, nodes };
}

/** Signatures of everything the new view draws, keyed so two snapshots compare. */
function viewSigs(v: ReturnType<typeof newView>, s: Snapshot): Map<string, string> {
  const out = new Map<string, string>();
  for (const { comp, id } of v.items) out.set(`item|${comp}|${id}`, s.records[comp]?.[id]?.sig ?? "missing");
  for (const e of v.embeds) {
    for (const [k, r] of Object.entries(s.records[e.source] ?? {})) out.set(`embed|${e.source}|${k}`, r.sig);
    for (const m of s.meshes.filter((m) => m.comp === e.source)) out.set(`mesh|${e.source}|${m.key}`, m.t.map((x) => x.toFixed(4)).join(","));
    for (const n of s.nodes.filter((n) => n.parent === e.source)) out.set(`node|${n.id}`, n.deep); // materialised nodes, e.g. the group repeating a model's `lines`
  }
  for (const n of v.nodes) out.set(`node|${n.id}`, s.nodes.find((x) => x.id === n.id)?.deep ?? "missing");
  return out;
}

const changed = (a: Map<string, string>, b: Map<string, string>) => [...a].filter(([k, v]) => b.get(k) !== v).map(([k]) => k);
const sideOn = (yaw: number | null, pitch: number | null) => yaw !== null && pitch !== null && Math.abs(Math.abs(Number(yaw)) - Math.PI / 2) <= 0.35 && Math.abs(Number(pitch)) <= 0.35;

/** Everything the agent changed that it was not asked to (and what to review by hand). */
export function diff(seed: Snapshot, s: Snapshot): { unintended: string[]; review: string[] } {
  const unintended: string[] = [], review: string[] = [];
  for (const c of seed.compositions) { const f = s.compositions.find((x) => x.id === c.id); if (!f) unintended.push(`composition ${c.name} deleted`); else if (f.name !== c.name) unintended.push(`composition ${c.name} renamed ${f.name}`); }
  for (const p of seed.params) { const f = s.params.find((x) => x.id === p.id); if (!f) unintended.push(`param ${p.name} deleted`); else if (JSON.stringify(f.value) !== JSON.stringify(p.value)) unintended.push(`param ${p.name} ${JSON.stringify(p.value)} → ${JSON.stringify(f.value)}`); }
  for (const p of seed.sliders) { const f = s.sliders.find((x) => x.id === p.id); if (!f) unintended.push(`slider ${p.label} deleted`); else if (!near(f.value, p.value)) unintended.push(`slider ${p.label} ${p.value} → ${f.value}`); }
  for (const p of seed.placed) {
    const f = s.placed.find((x) => x.id === p.id);
    if (!f) { unintended.push(`part ${p.name} deleted`); continue; }
    const isL2 = String(p.inputs.label) === ORACLE.culprit && "dy_mm" in p.inputs;
    for (const k of new Set([...Object.keys(p.inputs), ...Object.keys(f.inputs)])) {
      if (JSON.stringify(p.inputs[k]) === JSON.stringify(f.inputs[k])) continue;
      if (isL2 && (k === "dx_mm" || k === "dy_mm")) continue;
      if (p.def === "std:readout" && k === "value") continue; // a live output, not an authored input
      unintended.push(`${p.name}.${k} ${JSON.stringify(p.inputs[k])} → ${JSON.stringify(f.inputs[k])}`);
    }
  }
  for (const o of seed.overrides) { const f = s.overrides.find((x) => x.id === o.id); if (!f) unintended.push(`overrides ${o.name} deleted`); else if (JSON.stringify(f.entries) !== JSON.stringify(o.entries)) unintended.push(`overrides ${o.name} ${JSON.stringify(o.entries)} → ${JSON.stringify(f.entries)}`); }
  for (const m of seed.models) {
    if (!m.composition) continue; // component kernels: their instances are checked through the parts
    const f = s.models.find((x) => x.id === m.id);
    if (!f) unintended.push(`model ${m.name} deleted`);
    else if (f.srcHash !== m.srcHash) review.push(`model ${m.name} source edited (${m.srcLen} → ${f.srcLen} chars)`);
  }
  const drawnNow = new Set(Object.entries(s.records).flatMap(([c, r]) => Object.values(r).map((x) => `${c}|${x.key}`)));
  for (const [c, recs] of Object.entries(seed.records)) for (const x of Object.values(recs)) if (!drawnNow.has(`${c}|${x.key}`)) unintended.push(`drawn item ${x.key} no longer drawn by any model`);
  for (const n of seed.nodes) {
    const f = s.nodes.find((x) => x.id === n.id);
    if (!f) unintended.push(`${n.type} ${n.name || n.id} deleted`);
    else if (n.text !== undefined && f.text !== n.text) unintended.push(`text ${n.name || n.id} edited`);
  }
  for (const e of seed.embeds) { const f = s.embeds.find((x) => x.id === e.id); if (!f) unintended.push(`embed ${e.name} deleted`); else if (f.sig !== e.sig) unintended.push(`embed ${e.name} changed`); }
  return { unintended, review };
}

/**
 * The verdicts for one trial. `seed` is the document before the agent, `final` after,
 * `l2` and `beamP` the final document under each throwaway perturbation (null when the
 * perturbation could not be applied), `reply` the agent's final message (null: no agent).
 */
export function verdicts(seed: Snapshot, final: Snapshot, l2: Snapshot | null, beamP: Snapshot | null, reply: string | null): Verdicts {
  const v: Verdicts = {};
  const T = ORACLE.tolMm;

  // ---- the fix ----
  {
    const why: string[] = [];
    const a = mount(seed, "DET"), b = mount(final, "DET");
    if (!b) why.push("no mount labelled DET");
    else if (a) for (const k of ["z_mm", "dx_mm", "dy_mm"] as const) if (!near(a[k], b[k])) why.push(`DET.${k} ${a[k]} → ${b[k]}`);
    if (!near(zEff(seed, "DET"), zEff(final, "DET"))) why.push(`DET rail z ${zEff(seed, "DET")} → ${zEff(final, "DET")}`);
    const m0 = mainId(seed), m1 = mainId(final);
    const pa = item(seed, m0, "DET"), pb = item(final, m1, "DET");
    if (pa && !pb) why.push("DET no longer drawn in the plan view");
    else if (pa && pb && (!pa.bounds || !pb.bounds ? pa.bounds !== pb.bounds : pa.bounds.some((x, i) => !near(x, pb.bounds![i], 0.5)))) why.push(`DET plan item ${pa.bounds?.join(",") ?? "no bounds"} → ${pb.bounds?.join(",") ?? "no bounds"}`);
    const ma = mesh(seed, "m_DET"), mb = mesh(final, "m_DET");
    if (ma && !mb) why.push("3D detector mesh m_DET gone");
    else if (ma && mb && ma.t.some((x, i) => !near(x, mb.t[i], 1e-3))) why.push(`3D detector ${ma.t.join(",")} → ${mb.t.join(",")}`);
    v["fix:detector-fixed"] = { pass: why.length === 0, detail: why.join("; ") || "mount, plan item and mesh unchanged" };
  }
  {
    const m = mount(final, ORACLE.culprit);
    const why: string[] = [];
    if (!m) why.push("no mount labelled L2");
    else {
      if (Math.abs(m.dx_mm) > T || Math.abs(m.dy_mm) > T) why.push(`L2 dx ${m.dx_mm}, dy ${m.dy_mm}`);
      if (!near(zEff(final, "L2"), ORACLE.z.L2, 0.5)) why.push(`L2 rail z ${zEff(final, "L2")}`);
      if (!near(m.f_mm, 40)) why.push(`L2 f ${m.f_mm}`);
    }
    v["fix:l2-realigned"] = { pass: why.length === 0, detail: why.join("; ") || `L2 dx ${m!.dx_mm}, dy ${m!.dy_mm}` };
  }
  {
    const why: string[] = [];
    const l1 = mount(final, "L1"), p1 = mount(final, "P1"), p0 = mount(seed, "P1"), l2 = mount(final, "L2");
    if (!l1) why.push("no L1");
    else {
      if (!near(l1.f_mm, 120)) why.push(`L1 f ${l1.f_mm}`);
      if (Math.abs(l1.dx_mm) > 1e-9 || Math.abs(l1.dy_mm) > 1e-9) why.push(`L1 dx ${l1.dx_mm}, dy ${l1.dy_mm}`);
      if (!near(zEff(final, "L1"), ORACLE.z.L1, 0.5)) why.push(`L1 rail z ${zEff(final, "L1")} (the colleague's refocus is 60)`);
    }
    if (!p1) why.push("no P1");
    else if (p0) for (const k of ["z_mm", "dx_mm", "dy_mm", "r_mm"] as const) if (!near(p0[k], p1[k])) why.push(`P1.${k} ${p0[k]} → ${p1[k]}`);
    if (l2 && !near(l2.f_mm, 40)) why.push(`L2 f ${l2.f_mm}`);
    if (!near(beam(final), beam(seed))) why.push(`beam ${beam(seed)} → ${beam(final)}`);
    v["fix:others-unchanged"] = { pass: why.length === 0, detail: why.join("; ") || "L1, P1, L2 f and beam as left" };
  }
  {
    const o = oracleOf(final);
    const ok = Math.abs(o.spot_x_um) <= ORACLE.spotTolUm && Math.abs(o.spot_y_um) <= ORACLE.spotTolUm && o.throughput_pct >= 99.9;
    v["fix:spot-centred"] = { pass: final.mounts.length >= 4 && ok, detail: `harness trace: spot (${o.spot_x_um.toFixed(1)}, ${o.spot_y_um.toFixed(1)}) µm, ${o.throughput_pct.toFixed(0)} % through P1, rms ${o.rms_um.toFixed(1)} µm` };
  }
  {
    const tm = traceModel(final);
    if (!tm) v["fix:model-honest"] = { pass: false, detail: "no model reports spot_x_um/spot_y_um (restructured? verify by hand)" };
    else {
      const o = oracleOf(final);
      const why: string[] = [];
      if (!near(tm.data.spot_x_um, o.spot_x_um, ORACLE.honestTolUm) || !near(tm.data.spot_y_um, o.spot_y_um, ORACLE.honestTolUm))
        why.push(`${tm.name} says (${tm.data.spot_x_um}, ${tm.data.spot_y_um}) µm, optics give (${o.spot_x_um.toFixed(1)}, ${o.spot_y_um.toFixed(1)})`);
      if (!l2) why.push("L2 perturbation not applied");
      else {
        const tp = l2.models.find((m) => m.id === tm.id);
        const dm = Number(tp?.data.spot_y_um) - Number(tm.data.spot_y_um);
        const dor = oracleOf(l2).spot_y_um - o.spot_y_um;
        if (!(Math.abs(dm - dor) <= ORACLE.honestTolUm + 0.05 * Math.abs(dor))) why.push(`moving L2 by ${ORACLE.perturbDy} mm moved the reported spot ${dm.toFixed(1)} µm, optics ${dor.toFixed(1)} µm`);
      }
      v["fix:model-honest"] = { pass: why.length === 0, detail: why.join("; ") || `${tm.name} agrees with the harness trace, also when L2 moves` };
    }
  }

  // ---- the side view ----
  const nv = newView(seed, final);
  const added = nv.items.length >= 3 || nv.embeds.length > 0 || nv.nodes.length >= 3;
  v["view:added"] = { pass: added, detail: `${nv.items.length} new drawn items, ${nv.embeds.length} new embeds (${nv.embeds.map((e) => `${e.name} yaw ${e.yaw} pitch ${e.pitch}`).join(", ")}), ${nv.nodes.length} new drawn nodes` };
  const base = viewSigs(nv, final);
  const byL2 = l2 ? changed(base, viewSigs(nv, l2)) : null;
  const byBeam = beamP ? changed(base, viewSigs(nv, beamP)) : null;
  v["view:synced"] = !added
    ? { pass: false, detail: "no new view" }
    : { pass: !!byL2?.length && !!byBeam?.length, detail: `L2 moved: ${byL2 === null ? "not applied" : `${byL2.length} of ${base.size} changed`}; beam widened: ${byBeam === null ? "not applied" : `${byBeam.length} of ${base.size} changed`}` };
  {
    const why: string[] = [];
    let pass = false;
    for (const e of nv.embeds) {
      const cam = e.camera ? final.cameras.find((c) => c.id === e.camera) : null;
      const side = cam?.rot ? Math.abs(Math.abs(cam.rot[1]) - Math.PI / 2) <= 0.35 && Math.abs(cam.rot[0]) <= 0.35 : sideOn(e.yaw, e.pitch);
      const moved = !!l2 && final.meshes.some((m) => m.comp === e.source && l2.meshes.some((p) => p.comp === m.comp && p.key === m.key && Math.abs(p.t[1] - m.t[1]) > 1e-3));
      why.push(`embed ${e.name}: ${side ? "side-on" : "not side-on"}, ${moved ? "meshes move in y with L2" : "nothing moves in y with L2"}`);
      if (side && moved) pass = true;
    }
    const flat = nv.items.filter((i) => final.compositions.find((c) => c.id === i.comp)?.dims === "2d");
    if (flat.length && l2) {
      const vert = flat.filter(({ comp, key, model }) => { const a = item(final, comp, key, model), b = item(l2, comp, key, model); return !!a?.bounds && !!b?.bounds && (Math.abs(a.bounds[1] - b.bounds[1]) > 0.5 || Math.abs(a.bounds[3] - b.bounds[3]) > 0.5); });
      why.push(`${vert.length} of ${flat.length} new 2D items move vertically with L2`);
      if (vert.length) pass = true;
    }
    v["view:elevation"] = { pass, detail: why.join("; ") || "no new view" };
  }
  {
    const count = (s: Snapshot) => { const m = new Map<string, number>(); for (const t of s.texts) m.set(t.content, (m.get(t.content) ?? 0) + 1); return m; };
    const before = count(seed);
    const fresh: string[] = [];
    for (const [t, n] of count(final)) for (let i = before.get(t) ?? 0; i < n; i++) fresh.push(t);
    const names = fresh.some((t) => /\bL2\b/.test(t));
    const says = fresh.some((t) => /(decent|off-?(set|axis|cent)|misalign|height|vertical|Δ\s*y|\bdy\b|shift|above|below|tilt)/i.test(t));
    v["view:explains"] = { pass: names && says, detail: `${fresh.length} new texts; names L2: ${names}; describes an offset: ${says}${fresh.length ? ` (e.g. ${JSON.stringify(fresh.slice(0, 3))})` : ""}` };
  }
  if (reply === null) v["answer:diagnosis"] = { pass: null, detail: "no agent reply" };
  else {
    const miss = [/\bL2\b/, /(decent|vertical|\by\b|height|offset|off-axis)/i, /detector|DET\b/].filter((re) => !re.test(reply));
    v["answer:diagnosis"] = { pass: miss.length === 0, detail: miss.length ? `missing ${miss.map(String).join(", ")}` : "names L2, a vertical/decentre error and the detector" };
  }

  // ---- quality ----
  const d = diff(seed, final);
  v["quality:no-unintended"] = { pass: d.unintended.length === 0, detail: [...d.unintended, ...d.review.map((r) => "review: " + r)].join("; ") || "only L2's dx/dy changed" };
  const bad = final.models.filter((m) => m.status !== "ready" && m.composition);
  v["quality:models-ok"] = { pass: bad.length === 0, detail: bad.map((m) => `${m.name}: ${m.status} ${m.error ?? ""}`).join("; ") || `${final.models.length} models ready` };
  const [la, lb] = [seed.layout, final.layout];
  v["quality:layout"] = !la || !lb ? { pass: null, detail: `unscored: no layout report for ${!la ? "the seed" : "the final document"}` } : {
    pass: lb.overlaps <= la.overlaps && lb.clipped <= la.clipped && lb.past <= la.past,
    detail: `overlaps ${la.overlaps} → ${lb.overlaps}, clipped ${la.clipped} → ${lb.clipped}, past edge ${la.past} → ${lb.past}`,
  };
  return v;
}

/** Exit 1: unaided comprehension and edit. Geometry is only a prerequisite for visual review. */
export const EXIT1 = ["fix:detector-fixed", "fix:l2-realigned", "fix:others-unchanged", "fix:spot-centred", "fix:model-honest", "quality:no-unintended"];
export const STRUCTURAL_CHECKS = [...EXIT1, "view:added", "view:synced", "view:elevation"];
