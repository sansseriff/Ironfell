/**
 * The iron_run scripts that build the workbench and refresh its sources. Each is a plain
 * JavaScript function body for `__iron.code.run` (the in-app agent's iron_run tool runs
 * the same): `iron` and `console` in scope, top-level await, a returned value.
 *
 *   buildScript()   one transaction, one undo step: the controls, the optics model, the
 *                   ray diagram, a 3D bench composition embedded in the page, the
 *                   through-focus plot and the readouts. Refuses if already built.
 *   updateScript()  replaces the three models' sources in place (one undo step), keeping
 *                   sliders, drags and wiring: the loop for iterating on models.ts.
 */
import { ACTIONS, COLORS, LAYOUT, LEGEND, MODEL_NAMES, SLIDERS, SOURCES } from './models';

export interface BuildOptions {
  /** 'auto': the empty 2D page named main (else any empty 2D page, else a new page); 'new': always a new page; or a composition id. */
  page?: 'auto' | 'new' | string;
}

const J = JSON.stringify;

export function buildScript(o: BuildOptions = {}): string {
  return `// Optical workbench (run-iron/examples/optical-workbench): build.
const SOURCES = ${J(SOURCES)};
const NAMES = ${J(MODEL_NAMES)};
const LAYOUT = ${J(LAYOUT)};
const SLIDERS = ${J(SLIDERS)};
const ACTIONS = ${J(ACTIONS)};
const LEGEND = ${J(LEGEND)};
const C = ${J(COLORS)};
const WANT = ${J(o.page ?? 'auto')};

const idx = await iron.index();
const built = idx.codeModels.find((m) => m.name === NAMES.optics);
if (built) return { ok: false, built: true, optics: built.id, note: 'already built: run the update script to refresh the sources' };

const tx = await iron.tx();
let page;
if (WANT === 'new') page = null;
else if (WANT !== 'auto') page = WANT;
else {
  // The page on screen in a fresh document is the empty 2D "main" (index() does not say which is shown).
  const empty = idx.compositions.filter((c) => c.dims === '2d' && c.children === 0);
  page = (empty.find((c) => c.name === 'main') || empty[0] || {}).id || null;
}
const pageRef = page || tx.createComposition('Optical workbench', '2d');
const bench = tx.createComposition('Optical bench 3D', '3d');

// Controls: a column of sliders, the focus actions, the legend.
const col = tx.stack(pageRef, { x: LAYOUT.controls.x, y: LAYOUT.controls.y, width: LAYOUT.controls.width, gap: 26, name: 'workbench controls' });
tx.createNode(col, 'text', { name: 'title', content: 'Optical workbench', fontSize: 22, fontWeight: 700, fill: C.ink });
tx.createNode(col, 'text', { name: 'subtitle', content: 'A thin lens on a 1 m rail: drag the lens or screen', fontSize: 13, fill: C.muted });
const s = {};
for (const sp of SLIDERS) {
  s[sp.key] = tx.place('std:slider', col, { name: sp.key, width: LAYOUT.controls.width - 76,
    inputs: { label: sp.label, level: sp.level, min: sp.min, max: sp.max, unit: 1, step: sp.step, readout: true, suffix: sp.suffix, digits: sp.digits } });
}
const settings = {};
for (const sp of SLIDERS) settings[sp.key] = s[sp.key].out('value');
const optics = tx.createCodeModel(pageRef, { name: NAMES.optics, inputs: settings, source: SOURCES.optics });

const buttons = tx.grid(col, { name: 'focus actions', width: LAYOUT.controls.width, gridTemplateColumns: 2, gap: 8 });
for (const a of ACTIONS) tx.place('std:button', buttons, { name: a.label, inputs: { label: a.label, model: optics, action: a.action } });
tx.place('std:legend', col, { name: 'ray legend', inputs: { entries: LEGEND } });

// The linked views: the 2D ray diagram (its carriers drag the lens and screen sliders),
// the 3D bench, the through-focus plot and the readouts, all reading the one analysis.
const diagram = tx.createCodeModel(pageRef, { name: NAMES.diagram, inputs: { a: optics.out(), lens: s.lens.out('value'), screen: s.screen.out('value') }, source: SOURCES.diagram });
const bench3d = tx.createCodeModel(bench, { name: NAMES.bench3d, inputs: { b: optics.out('bench') }, source: SOURCES.bench3d });
const view = tx.embed(pageRef, bench, { name: 'bench view', x: LAYOUT.bench.x, y: LAYOUT.bench.y, width: LAYOUT.bench.width, height: LAYOUT.bench.height, view: 'iso' });

const plot = tx.place('std:plot', pageRef, { name: 'through-focus', x: LAYOUT.plot.x, y: LAYOUT.plot.y, width: LAYOUT.plot.width, height: LAYOUT.plot.height,
  inputs: { data: optics.out('curve'), xKey: 'z', y_scale: 'log', cursor: s.screen.out('value'),
    title: 'Blur on the screen through focus', x_label: 'screen position (mm)', y_label: 'spot diameter (µm)' } });
tx.place('std:plot_line', plot, { inputs: { dataKey: 'blur_um', stroke: C.tip, strokeWidth: 2 } });
tx.place('std:plot_line', plot, { inputs: { dataKey: 'airy_um', stroke: C.muted, strokeWidth: 1.5, strokeDasharray: '6 3' } });
tx.place('std:plot_axis', plot, { name: 'sharp limit', inputs: { axis: 'y', at: optics.out('threshold_um'), label: 'sharp', stroke: C.ok, strokeDasharray: '4 3' } });
tx.place('std:plot_axis', plot, { name: 'best focus', inputs: { axis: 'x', at: optics.out('best_screen_mm'), label: 'best focus', stroke: C.image } });
tx.place('std:plot_legend', plot, { inputs: { position: 'top-right', entries: [{ label: 'spot (defocus ⊕ Airy)', color: C.tip }, { label: 'Airy disc', color: C.muted, style: 'dashed' }] } });

const ro = tx.grid(pageRef, { name: 'focus readouts', x: LAYOUT.readouts.x, y: LAYOUT.readouts.y, width: LAYOUT.readouts.width, gridTemplateColumns: 3, gap: 12 });
tx.place('std:readout', ro, { name: 'spot', inputs: { label: 'Spot on screen (µm)', value: optics.out('spot_um'), fontSize: 28, color: C.tip, reference: optics.out('threshold_um'), reference_label: 'sharp at' } });
tx.place('std:readout', ro, { name: 'focus error', inputs: { label: 'Focus error (mm)', value: optics.out('focus_error_mm'), fontSize: 20, reference: 0, reference_label: 'best' } });
tx.place('std:readout', ro, { name: 'depth of focus', inputs: { label: 'Depth of focus ± (mm)', value: optics.out('dof_mm'), fontSize: 20 } });
tx.place('std:readout', ro, { name: 'image distance', inputs: { label: 'Image distance v (mm)', value: optics.out('v_mm') } });
tx.place('std:readout', ro, { name: 'magnification', inputs: { label: 'Magnification', value: optics.out('m') } });
tx.place('std:readout', ro, { name: 'working f-number', inputs: { label: 'Working f-number', value: optics.out('N_working') } });

const r = await tx.commit('optical workbench');
return { ok: r.ok, errors: r.errors, codeModels: r.codeModels, layout: r.layout,
  ids: { page: page || pageRef.id, bench: bench.id, optics: optics.id, diagram: diagram.id, bench3d: bench3d.id, view: view.id, plot: plot.id,
    sliders: Object.fromEntries(Object.entries(s).map(([k, v]) => [k, v.id])) } };
`;
}

export function updateScript(): string {
  return `// Optical workbench (run-iron/examples/optical-workbench): refresh the model sources.
const SOURCES = ${J(SOURCES)};
const NAMES = ${J(MODEL_NAMES)};
const idx = await iron.index();
const tx = await iron.tx();
const found = {};
for (const [k, name] of Object.entries(NAMES)) {
  const m = idx.codeModels.find((c) => c.name === name);
  if (!m) return { ok: false, missing: name, note: 'not built: run the build script first' };
  tx.setCodeModel(m.id, { source: SOURCES[k] });
  found[k] = m.id;
}
const r = await tx.commit('optical workbench: update models');
return { ok: r.ok, errors: r.errors, codeModels: r.codeModels, layout: r.layout, ids: found };
`;
}

/** A read-only check of the built workbench: each model's status and scene size, and the verdict. */
export function checkScript(): string {
  return `const NAMES = ${J(MODEL_NAMES)};
const idx = await iron.index();
const models = Object.values(NAMES).map((name) => {
  const m = idx.codeModels.find((c) => c.name === name);
  return m ? { name, id: m.id, status: m.status, error: m.error, sceneItems: m.sceneItems } : { name, missing: true };
});
const optics = idx.codeModels.find((c) => c.name === NAMES.optics);
const d = optics ? (await iron.get(optics.id)).data : null;
const sliders = Object.fromEntries(idx.sliders.map((s) => [s.name, s.value]));
return { models, sliders, verdict: d && { level: d.level, status: d.status, advice: d.advice, spot_um: d.spot_um, v_mm: d.v_mm, best_screen_mm: d.best_screen_mm } };
`;
}
