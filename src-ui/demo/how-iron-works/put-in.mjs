// Makes the demo's pages about Iron itself from the files beside this one: their modules, their programs, and the controls.
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/how-iron-works/put-in.mjs     writes src-ui/demo/demo.json; needs a dev server
// `script()` is the same as one iron script, for a test or another document.
import { createRequire } from 'node:module'; import { readFileSync, writeFileSync } from 'node:fs';
import { flows, places } from './parts.module.js';
const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8');
export const MODULES = { 'iron parts': 'parts', story: 'story', diagram: 'diagram', player: 'player', 'edge recorded': 'edge-recorded', 'edge stories': 'edge-stories' };
/** `params`: how they begin. `choices`: a row of buttons for a param, [id, label]. `along`: where Play and the slider stand. */
export const PAGES = {
  'how iron works': { source: 'page.js', params: { flow: 'drag', place: 'web', at: 0 }, along: { x: 60, y: 948, width: 1500 }, choices: [
    { of: 'place', stack: { x: 1366, y: 18, gap: 8 }, options: Object.entries(places).map(([id, p]) => [id, p.name]) },
    { of: 'flow', stack: { x: 60, y: 900, width: 1500, justifyContent: 'space-between' }, options: flows.map((f) => [f.id, f.name]) }] },
  'how programs run': { source: 'programs.page.js', params: { flow: 'slide', at: 0 }, along: { x: 40, y: 940, width: 1810 }, choices: [
    { of: 'flow', stack: { x: 40, y: 890, gap: 12 }, options: [...read('edge-stories.module.js').matchAll(/^ {2}(\w+): \{ name: '([^']+)', lead/gm)].map(([, id, name]) => [id, name]) }] },
};

export const script = () => `const modules = ${JSON.stringify(Object.fromEntries(Object.entries(MODULES).map(([n, f]) => [n, read(`${f}.module.js`)])))}, pages = ${JSON.stringify(Object.entries(PAGES).map(([name, p]) => ({ name, ...p, source: read(p.source) })))}, made = {};
const old = [...(await iron.index()).compositions.filter((c) => pages.some((p) => p.name === c.name)), ...(await iron.source.list({ limit: 200 })).sources.filter((s) => s.kind === 'module' && s.name in modules)];
if (old.length) { const gone = await iron.tx(); for (const { id } of old) gone.delete(id); await gone.commit('Take them out'); }
const tx = await iron.tx();
for (const name in modules) tx.createModule(name, modules[name]);
for (const { name, source, params, choices, along: place } of pages) {
  const page = tx.createComposition(name), inputs = Object.fromEntries(Object.entries(params).map(([k, v]) => [k, tx.createParam(page, k, v)])), m = tx.createCodeModel(page, { name, inputs, source });
  const button = (parent, name, inputs) => tx.place('std:button', parent, { name, inputs: { model: m, ...inputs } });
  // One of several: the one that a param stands at is filled.
  for (const { of, stack, options } of choices) { const row = tx.stack(page, { name: of + 's', flexDirection: 'row', ...stack }); for (const [id, label] of options) tx.set(button(row, label, { label, action: 'choose', args: { [of]: id } }), { color: { bind: inputs[of].out().formula + " == '" + id + "' ? @accent : 0 / 0" } }); }
  const along = tx.stack(page, { name: 'along', flexDirection: 'row', gap: 10, alignItems: 'center', ...place });
  button(along, 'play', { label: m.out('label'), action: 'play', color: '@accent' }); button(along, 'back', { label: 'Step back', action: 'back' }); button(along, 'on', { label: 'Step on', action: 'on' });
  // Playing adds to where the person put it, and a drag writes back through the sum.
  const slider = tx.place('std:slider', along, { name: 'how far', flexGrow: 1, inputs: { min: 0, max: m.out('last'), step: 0.01, unit: 1, color: '@accent' } });
  tx.set(slider, { level: { bind: inputs.at.out().formula + ' + ' + m.out('played').formula } });
  made[name] = { page, model: m };
}
const r = await tx.commit('How Iron works'); if (!r.ok || r.codeModels?.some((c) => c.error)) throw new Error(JSON.stringify(r).slice(0, 2000));
return Object.fromEntries(Object.entries(made).map(([name, { page, model }]) => [name, { page: page.id, model: model.id }]));`;

if (import.meta.main) {
  const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
  try {
    const p = await browser.newPage(); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => globalThis.__documentOpened);
    const r = await p.evaluate((s) => __iron.code.run(s), script()); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 2000));
    writeFileSync(new URL('../demo.json', import.meta.url), await p.evaluate(() => __iron.save())); console.log(JSON.stringify(r.returned));
  } finally { await browser.close(); }
}
