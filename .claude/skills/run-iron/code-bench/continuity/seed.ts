/**
 * The unfamiliar document a fresh agent inherits: a PDN (power delivery network)
 * decoupling study for one rail, as a colleague left it. It is built through the
 * same `tx.*` SDK the agents use, so it survives schema bumps (a saved JSON fixture
 * would stop loading at the next `serial::SCHEMA`), and then given a little history
 * of hand edits (`PRE_HISTORY_JS`) so the agent has a person's changes to discover.
 *
 * Names are the author's, not the benchmark's: `zsum_v2`, `cap moves`, `legacy_k`.
 * Nothing in the agent's prompts describes this document; turn 1 asks it to find out.
 *
 * Both scripts run inside `__iron.code.run` (plain JavaScript, top-level await) and
 * return the ledger entries (ledger.ts) that later turns must preserve.
 */
import { wired } from "../wired";

/** The bank component's kernel: one decoupling bank's impedance |Z(f)| and self-resonance. */
export const BANK_KERNEL = wired(String.raw`function draw({ C_uF, esl_nH, esr_mOhm, count }, ui) {
  const F = [];
  for (let i = 0; i <= 48; i++) F.push(Math.pow(10, 3 + (i * 5) / 48));
  const n = Math.max(1, count || 1);
  const z = F.map((f) => {
    const w = 2 * Math.PI * f;
    const x = w * esl_nH * 1e-9 - 1 / (w * C_uF * 1e-6);
    return Math.hypot(esr_mOhm * 1e-3, x) / n;
  });
  const srf = 1 / (2 * Math.PI * Math.sqrt(esl_nH * 1e-9 * C_uF * 1e-6));
  return {
    data: { z, srf },
    scene: [
      ui.rect({ key: 'card', x: 0, y: 0, width: 150, height: 54, rx: 6, fill: '#f1f3f5', stroke: '#adb5bd', strokeWidth: 1, inert: true }),
      ui.text({ key: 'qty', x: 10, y: 20, content: n + ' × ' + C_uF + ' µF', fontSize: 13, fill: '#212529' }),
      ui.text({ key: 'srf', x: 10, y: 40, content: 'ESL ' + esl_nH + ' nH, ESR ' + esr_mOhm + ' mΩ', fontSize: 11, fill: '#495057' }),
    ],
  };
}`, ["z", "srf"]);

/** The rail model: parallel banks plus placement-dependent mounting inductance, and the floorplan. */
export const ZSUM_SOURCE = wired(String.raw`function draw({ bulk, mid, hf, vdd, ripple, istep, moves, lplane_pH }, ui) {
  // rev B: target Z = Vdd * ripple / I_step, 1 kHz to 100 MHz. Each cap's loop L: plane spreading + 40 pH per mm
  // from U7 (10 px = 1 mm); the six loops are in parallel.
  const F = [];
  for (let i = 0; i <= 48; i++) F.push(Math.pow(10, 3 + (i * 5) / 48));
  const zt = (vdd * ripple) / 100 / istep;
  const IC = { x: 570, y: 150 };
  const caps = [['c1', 330, 'mid'], ['c2', 400, 'mid'], ['c3', 470, 'hf'], ['c4', 670, 'hf'], ['c5', 740, 'mid'], ['c6', 810, 'mid']];
  const scene = [];
  scene.push(ui.rect({ key: 'board', x: 280, y: 80, width: 600, height: 150, rx: 4, fill: '#e6f4ea', stroke: '#2b8a3e', strokeWidth: 1, inert: true }));
  scene.push(ui.rect({ key: 'ic', x: IC.x - 40, y: IC.y - 40, width: 80, height: 56, fill: '#343a40', inert: true }));
  scene.push(ui.text({ key: 'ic_lbl', x: IC.x, y: IC.y - 8, content: 'U7', fontSize: 13, fill: '#ffffff', textAnchor: 'middle' }));
  let dsum = 0;
  for (const [key, x0, bank] of caps) {
    const x = (moves[key] && moves[key].x) ?? x0;
    const mm = Math.abs(x - IC.x) / 10;
    dsum += mm;
    scene.push(ui.rect({ key, x: x - 9, y: 182, width: 18, height: 10, fill: bank === 'hf' ? '#1c7ed6' : '#868e96', meta: { bank, mm },
      drag: { axis: 'x', drives: ui.override('moves', key, 'x'), value: x, min: 300, max: 860, snap: [x0] } }));
    scene.push(ui.text({ key: key + '_lbl', x, y: 210, content: key, fontSize: 10, fill: '#495057', textAnchor: 'middle' }));
  }
  const r2 = (v) => Math.round(v * 100) / 100;
  const ok = Array.isArray(bulk) && Array.isArray(mid) && Array.isArray(hf) && bulk.length === F.length;
  if (!ok) return { data: { f: [], z: [], zt: [], bulk: [], mid: [], hf: [], zmax_mOhm: 0, fworst_MHz: 0, zt_mOhm: r2(zt * 1e3), margin_dB: 0 }, scene };
  const lmount = ((lplane_pH + (40 * dsum) / caps.length) * 1e-12) / caps.length;
  const z = [];
  let zmax = 0, fworst = F[0];
  for (let i = 0; i < F.length; i++) {
    const w = 2 * Math.PI * F[i];
    const zi = 1 / (1 / bulk[i] + 1 / (mid[i] + w * lmount) + 1 / (hf[i] + w * lmount));
    if (zi > zmax) { zmax = zi; fworst = F[i]; }
    z.push(zi * 1e3);
  }
  const mOhm = (a) => a.map((v) => v * 1e3);
  return { data: { f: F, z, zt: F.map(() => zt * 1e3), bulk: mOhm(bulk), mid: mOhm(mid), hf: mOhm(hf),
    zmax_mOhm: r2(zmax * 1e3), fworst_MHz: r2(fworst / 1e6), zt_mOhm: r2(zt * 1e3), margin_dB: r2(20 * Math.log10(zt / zmax)) }, scene };
}`, ["f", "z", "zt", "bulk", "mid", "hf", "zmax_mOhm", "fworst_MHz", "zt_mOhm", "margin_dB"]);

export const AUTHOR_TITLE = "VDD_CORE decoupling — rev B";
export const AUTHOR_NOTES = [
  "Rev B assumptions (M. Okafor): plane spreading L = 35 pH from the stackup sim, 40 pH/mm per cap loop.",
  "c6 dropped from the BOM after the courtyard review; c4 nudged toward U7 to clear the via fence.",
  "TODO: legacy_k was the old derating factor; check with SI before deleting.",
];

/** Builds the document from an empty page and returns ledger entries for what the author made. */
export const SEED_JS = String.raw`
const idx0 = await iron.index();
const page = idx0.compositions.find((c) => c.dims === '2d').id;
const tx = await iron.tx();
tx.set(page, { name: 'main' });
const notes = tx.createComposition('notes', '2d');
const title = tx.createNode(page, 'text', { name: 'title', x: 40, y: 24, content: ${JSON.stringify(AUTHOR_TITLE)}, fontSize: 22, fontWeight: 600 });

const controls = tx.stack(page, { name: 'rail inputs', x: 40, y: 80, flexDirection: 'column', gap: 14 });
const vdd = tx.place('std:slider', controls, { name: 'Vdd', width: 180, inputs: { label: 'Vdd', level: 0.9, min: 0.7, max: 1.2, step: 0.01, unit: 1, readout: true, suffix: ' V' } });
const ripple = tx.place('std:slider', controls, { name: 'Ripple', width: 180, inputs: { label: 'Ripple budget', level: 5, min: 1, max: 10, step: 0.5, unit: 1, readout: true, suffix: ' %' } });
const istep = tx.place('std:slider', controls, { name: 'Istep', width: 180, inputs: { label: 'Load step', level: 8, min: 1, max: 20, step: 0.5, unit: 1, readout: true, suffix: ' A' } });
const lplane = tx.createParam(page, 'lplane_pH', 35);
const legacy = tx.createParam(page, 'legacy_k', 0.82);
const moves = tx.createOverrides(page, 'cap moves');
const reset = tx.place('std:button', controls, { name: 'Reset placement', inputs: { label: 'Reset placement', target: moves, to: '{}' } });

const Bank = tx.defineComponent('DecapBank', {
  width: 150, height: 54,
  inputs: { C_uF: 10, esl_nH: 1, esr_mOhm: 5, count: 1 },
  outputs: { z: 'any', srf: 'number' },
  kernel: ${JSON.stringify(BANK_KERNEL)},
});
const banks = tx.stack(page, { name: 'banks', x: 280, y: 250, flexDirection: 'row', gap: 16 });
const bulk = tx.place(Bank, banks, { name: 'bulk', inputs: { C_uF: 100, esl_nH: 2, esr_mOhm: 10, count: 2 } });
const mid = tx.place(Bank, banks, { name: 'mid', inputs: { C_uF: 4.7, esl_nH: 0.8, esr_mOhm: 8, count: 6 } });
const hf = tx.place(Bank, banks, { name: 'hf', inputs: { C_uF: 0.1, esl_nH: 0.4, esr_mOhm: 30, count: 12 } });

const zsum = tx.createCodeModel(page, { name: 'zsum_v2', source: ${JSON.stringify(ZSUM_SOURCE)}, inputs: {
  bulk: bulk.out('z'), mid: mid.out('z'), hf: hf.out('z'),
  vdd: vdd.out('value'), ripple: ripple.out('value'), istep: istep.out('value'), moves, lplane_pH: lplane,
} });

const plot = tx.place('std:plot', page, { name: 'zplot', x: 280, y: 330, width: 640, height: 360, inputs: {
  data: zsum.out(), xKey: 'f', x_scale: 'log', y_scale: 'log', title: '|Z(f)| seen by U7', x_label: 'Frequency (Hz)', y_label: '|Z| (mΩ)' } });
tx.place('std:plot_line', plot, { name: 'total', inputs: { dataKey: 'z', stroke: '#1c7ed6', strokeWidth: 2.5 } });
tx.place('std:plot_line', plot, { name: 'target', inputs: { dataKey: 'zt', stroke: '#e03131', strokeDasharray: '6 3' } });
tx.place('std:plot_line', plot, { name: 'bulk line', inputs: { dataKey: 'bulk', stroke: '#868e96', strokeWidth: 1, opacity: 0.6 } });
tx.place('std:plot_line', plot, { name: 'mid line', inputs: { dataKey: 'mid', stroke: '#868e96', strokeWidth: 1, opacity: 0.6 } });
tx.place('std:plot_line', plot, { name: 'hf line', inputs: { dataKey: 'hf', stroke: '#1c7ed6', strokeWidth: 1, opacity: 0.4 } });
tx.place('std:plot_legend', plot, { name: 'legend', inputs: { entries: [{ label: 'total |Z|', color: '#1c7ed6' }, { label: 'target', color: '#e03131', style: 'dashed' }, { label: 'banks', color: '#868e96' }], position: 'bottom-left' } });

const results = tx.stack(page, { name: 'results', x: 960, y: 80, flexDirection: 'column', gap: 12 });
tx.place('std:readout', results, { name: 'worst', inputs: { label: 'Worst |Z| (mΩ)', value: zsum.out('zmax_mOhm'), fontSize: 26, reference: zsum.out('zt_mOhm'), reference_label: 'target' } });
tx.place('std:readout', results, { name: 'at', inputs: { label: 'At (MHz)', value: zsum.out('fworst_MHz') } });
tx.place('std:readout', results, { name: 'margin', inputs: { label: 'Margin (dB)', value: zsum.out('margin_dB') } });

const notesText = ${JSON.stringify(AUTHOR_NOTES)};
const noteRefs = notesText.map((content, i) => tx.createNode(notes, 'text', { name: 'note ' + (i + 1), x: 40, y: 40 + i * 32, content, fontSize: 14 }));
const r = await tx.commit('rev B decoupling study');
if (!r.ok) throw new Error('seed failed: ' + JSON.stringify(r.errors ?? r));
const bad = (r.codeModels ?? []).filter((m) => m.status === 'error');
if (bad.length) throw new Error('seed models not ready: ' + JSON.stringify(bad));

const ledger = [
  { id: 'author:title', owner: 'author', since: 0, about: 'the author\'s page title', kind: 'leaf', node: title.id, leaf: 'text.content', value: ${JSON.stringify(AUTHOR_TITLE)} },
  ...noteRefs.map((n, i) => ({ id: 'author:note' + (i + 1), owner: 'author', since: 0, about: 'author note ' + (i + 1) + ' on the notes page', kind: 'textOn', composition: 'notes', value: notesText[i] })),
  { id: 'author:legacy_k', owner: 'author', since: 0, about: 'unused param legacy_k (a TODO says keep it)', kind: 'paramNamed', name: 'legacy_k', value: 0.82 },
  { id: 'author:lplane', owner: 'author', since: 0, until: 6, about: 'plane spreading L = 35 pH', kind: 'paramNamed', name: 'lplane_pH', value: 35 },
  { id: 'author:bank-def', owner: 'author', since: 0, about: 'the DecapBank component is still the one the banks use', kind: 'instancesOf', name: 'DecapBank', min: 3 },
];
return { ledger, ids: { page, notes: notes.id, zsum: zsum.id, plot: plot.id, moves: moves.id, vdd: vdd.id, ripple: ripple.id, istep: istep.id, reset: reset.id, results: results.id, bulk: bulk.id, mid: mid.id, hf: hf.id, legacy: legacy.id, lplane: lplane.id } };
`;

/**
 * The colleague's hand edits before they left: c4 dragged toward U7 and c6 deleted from
 * the floorplan. Separate transactions, as a person makes them, so the document's history
 * and the drawn result both carry them.
 */
export const PRE_HISTORY_JS = String.raw`
const idx = await iron.index();
const ov = idx.overrides.find((o) => o.name === 'cap moves');
const tx = await iron.tx();
tx.setOverrides(ov.id, { c4: { x: 640 } });
await tx.commit('drag c4');
const c6 = (await iron.sceneItems()).find((s) => s.key === 'c6');
const tx2 = await iron.tx();
tx2.delete(c6.id);
await tx2.commit('delete c6');
return { ledger: [
  { id: 'prior:c4', owner: 'prior-human', since: 0, until: 15, about: 'c4 dragged to x 640 before the agent arrived', kind: 'drawnAt', key: 'c4', x: 640, tol: 2 },
  { id: 'prior:c6', owner: 'prior-human', since: 0, about: 'c6 deleted from the floorplan before the agent arrived', kind: 'notDrawn', key: 'c6' },
] };
`;
