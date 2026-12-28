// Makes the demo's page "how iron works" from the files beside this one: its three modules, its program, and the controls.
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/how-iron-works/put-in.mjs     writes src-ui/demo/demo.json; needs a dev server
// `script()` is the same as one iron script, for a test or another document.
import { createRequire } from 'node:module'; import { readFileSync, writeFileSync } from 'node:fs';
import { flows, places } from './parts.module.js';
const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8');
export const NAME = 'how iron works', MODULES = { 'iron parts': 'parts', story: 'story', diagram: 'diagram' };

export const script = () => `const modules = ${JSON.stringify(Object.fromEntries(Object.entries(MODULES).map(([n, f]) => [n, read(`${f}.module.js`)])))}, source = ${JSON.stringify(read('page.js'))};
const old = [...(await iron.index()).compositions.filter((c) => c.name === '${NAME}'), ...(await iron.source.list({ limit: 200 })).sources.filter((s) => s.kind === 'module' && s.name in modules)];
if (old.length) { const gone = await iron.tx(); for (const { id } of old) gone.delete(id); await gone.commit('Take it out'); }
const tx = await iron.tx();
const page = tx.createComposition('${NAME}');
for (const name in modules) tx.createModule(name, modules[name]);
const flow = tx.createParam(page, 'flow', 'drag'), place = tx.createParam(page, 'place', 'web'), at = tx.createParam(page, 'at', 0), run = tx.createParam(page, 'run', 0);
const m = tx.createCodeModel(page, { name: '${NAME}', inputs: { flow, place, at, run }, source });
const button = (parent, name, inputs) => tx.place('std:button', parent, { name, inputs: { model: m, ...inputs } });
// One of several: the one that a param stands at is filled.
const choice = (parent, param, args, options) => { for (const [id, label] of options) tx.set(button(parent, label, { label, action: 'choose', args: { [args]: id } }), { color: { bind: param.out().formula + " == '" + id + "' ? @accent : 0 / 0" } }); };
choice(tx.stack(page, { name: 'places', x: 1366, y: 18, flexDirection: 'row', gap: 8 }), place, 'place', ${JSON.stringify(Object.entries(places).map(([id, p]) => [id, p.name]))});
choice(tx.stack(page, { name: 'flows', x: 60, y: 900, width: 1500, flexDirection: 'row', justifyContent: 'space-between' }), flow, 'flow', ${JSON.stringify(flows.map((f) => [f.id, f.name]))});
const along = tx.stack(page, { name: 'along', x: 60, y: 948, width: 1500, flexDirection: 'row', gap: 10, alignItems: 'center' });
button(along, 'play', { label: m.out('label'), action: 'play', color: '@accent' }); button(along, 'back', { label: 'Step back', action: 'back' }); button(along, 'on', { label: 'Step on', action: 'on' });
// Playing adds to where the person put it, and a drag writes back through the sum.
const slider = tx.place('std:slider', along, { name: 'how far', flexGrow: 1, inputs: { min: 0, max: m.out('last'), step: 0.01, unit: 1, color: '@accent' } });
tx.set(slider, { level: { bind: at.out().formula + ' + ' + m.out('played').formula } });
// The program moves by ui.tick. A frame in which a program's clock starts does not ask for the next one (Editor::restless), so without this
// nothing moves until the pointer does: a clock of the document's own, which runs while the program has not come where the params are.
const frames = tx.place('std:clock', page, { name: 'frames' });
tx.set(frames, { playing: { bind: run.out().formula + ' != ' + m.out('done').formula + ' || ' + place.out().formula + ' != ' + m.out('there').formula } });
const r = await tx.commit('How Iron works'); if (!r.ok || r.codeModels?.some((c) => c.error)) throw new Error(JSON.stringify(r).slice(0, 2000));
return { page: page.id, model: m.id, layout: r.layout };`;

if (import.meta.main) {
  const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
  try {
    const p = await browser.newPage(); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => globalThis.__documentOpened);
    const r = await p.evaluate((s) => __iron.code.run(s), script()); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 2000));
    writeFileSync(new URL('../demo.json', import.meta.url), await p.evaluate(() => __iron.save())); console.log(JSON.stringify(r.returned));
  } finally { await browser.close(); }
}
