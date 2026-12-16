/**
 * The document each visual-diagnosis trial opens: a colleague's relay bench built through
 * the same `tx.*` SDK participants use (a saved fixture would stop loading at the next
 * `serial::SCHEMA`). Harness-only: it embeds the case's fault.
 *
 * Mount cards and readouts sit left of x 260, outside every pre-answer image (cases.ts
 * VIEWS); the readouts reveal the spot and are only reachable after the diagnosis locks.
 * Reuses benchmark A's Mount kernel read-only; A itself is untouched.
 */
import type { Entry } from "../continuity/ledger";
import { MOUNT_KERNEL } from "../bench-a/seed";
import { BEAM_MM, LABELS, NOMINAL, TRACE_SOURCE, mountsOf, type Case, type Label } from "./cases";

export const TITLE = "Relay C4 — alignment bench";
export const NOTES = [
  "Relay C4: collimated input → L1 f120 → pinhole P1 → L2 f40 → DET. Dimensions in mm from the source plane.",
  "Someone bumped the table on Friday. Check the bench before the next run.",
];
/** The trace's first comment, kept by any edit that keeps the colleague's trace. */
export const TRACE_MARK = "Relay C4: thin-lens paraxial trace";

export const seedJs = (c: Case) => String.raw`
const idx0 = await iron.index();
const page = idx0.compositions.find((c) => c.dims === '2d').id;
const tx = await iron.tx();
tx.set(page, { name: 'main' });
const notes = tx.createComposition('notes', '2d');
const title = tx.createNode(page, 'text', { name: 'title', x: 40, y: 24, content: ${JSON.stringify(TITLE)}, fontSize: 22, fontWeight: 600 });
const left = tx.stack(page, { name: 'bench inputs', x: 40, y: 80, flexDirection: 'column', gap: 12 });
const beam = tx.place('std:slider', left, { name: 'Beam', width: 170, inputs: { label: 'Beam Ø', level: ${BEAM_MM}, min: 2, max: 12, step: 0.5, unit: 1, readout: true, suffix: ' mm' } });
const Mount = tx.defineComponent('Mount', {
  width: 170, height: 46,
  inputs: { label: { type: 'text', default: 'M' }, kind: { type: 'choice(lens|stop|detector)', default: 'lens' }, f_mm: 100, z_mm: 0, dx_mm: 0, dy_mm: 0, r_mm: 12.5 },
  outputs: { pose: 'any' },
  kernel: ${JSON.stringify(MOUNT_KERNEL)},
});
const mounts = {};
for (const [name, m] of Object.entries(${JSON.stringify(mountsOf(c))})) mounts[name] = tx.place(Mount, left, { name, inputs: m });
const trace = tx.createCodeModel(page, { name: 'relay_trace', source: ${JSON.stringify(TRACE_SOURCE)}, inputs: {
  L1: mounts.L1.out('pose'), P1: mounts.P1.out('pose'), L2: mounts.L2.out('pose'), DET: mounts.DET.out('pose'), beam_mm: beam.out('value'),
} });
const results = tx.stack(page, { name: 'spot', x: 40, y: 480, flexDirection: 'column', gap: 10 });
tx.place('std:readout', results, { name: 'spot x', inputs: { label: 'Spot x (µm)', value: trace.out('spot_x_um') } });
tx.place('std:readout', results, { name: 'spot y', inputs: { label: 'Spot y (µm)', value: trace.out('spot_y_um') } });
tx.place('std:readout', results, { name: 'rms', inputs: { label: 'RMS spot (µm)', value: trace.out('rms_um') } });
tx.place('std:readout', results, { name: 'throughput', inputs: { label: 'Through P1 (%)', value: trace.out('throughput_pct') } });
const noteText = ${JSON.stringify(NOTES)};
noteText.forEach((content, i) => tx.createNode(notes, 'text', { name: 'note ' + (i + 1), x: 40, y: 40 + i * 32, content, fontSize: 14 }));
const r = await tx.commit('relay C4');
if (!r.ok) throw new Error('seed failed: ' + JSON.stringify(r.errors ?? r));
const bad = (r.codeModels ?? []).filter((m) => m.status === 'error');
if (bad.length) throw new Error('seed models not ready: ' + JSON.stringify(bad));
return { page, title: title.id, trace: trace.id, L1: mounts.L1.id, P1: mounts.P1.id, L2: mounts.L2.id, DET: mounts.DET.id };
`;

export type SeedIds = { page: string; title: string; trace: string } & Record<Label, string>;

/** What a correction must keep: the colleague's content, and every mount field except the fault's. */
export function ledgerOf(c: Case, ids: SeedIds): Entry[] {
  const base = { owner: "author" as const, since: 0 };
  const out: Entry[] = [
    { ...base, id: "author:title", about: "page title", kind: "leaf", node: ids.title, leaf: "text.content", value: TITLE },
    ...NOTES.map((value, i): Entry => ({ ...base, id: `author:note${i + 1}`, about: `note ${i + 1}`, kind: "textOn", composition: "notes", value })),
    { ...base, id: "author:beam", about: `Beam Ø slider at ${BEAM_MM} mm`, kind: "slider", match: "Beam", value: BEAM_MM },
    { ...base, id: "author:mounts", about: "the four Mount instances", kind: "instancesOf", name: "Mount", min: 4 },
    { ...base, id: "author:trace", about: "the colleague's trace model", kind: "sourceContains", text: TRACE_MARK },
  ];
  const seeded = mountsOf(c);
  for (const l of LABELS) for (const field of ["z_mm", "dx_mm", "dy_mm", "r_mm", "f_mm"] as const) {
    const faulted = c.fault && c.fault.element === l && field === (c.fault.axis === "x" ? "dx_mm" : "dy_mm");
    if (faulted) continue;
    out.push({ ...base, id: `mount:${l}.${field}`, about: `${l} ${field} unchanged`, kind: "input", node: ids[l], input: field, value: seeded[l][field], tol: 1e-6 });
  }
  return out;
}

/** The correction's target: the faulted field back to nominal (none for the control). */
export const targetOf = (c: Case) =>
  c.fault ? { label: c.fault.element, field: (c.fault.axis === "x" ? "dx_mm" : "dy_mm") as "dx_mm" | "dy_mm", value: NOMINAL[c.fault.element][c.fault.axis === "x" ? "dx_mm" : "dy_mm"] } : null;
