// The canvas of Iron, and the narratives that walk through it: one page with an input for each recording, whose moments have names, and a text for each story.
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/how-iron-works/iron.ts     puts it all into src-ui/demo/demo.json; needs a dev server
//   await make(page)     the same in the document that a browser's page (playwright) has open
import { createRequire } from 'node:module';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { places } from './places.module.js';
import { rooms, slot } from './rooms.module.js';
import { story } from '../../../map/told';
import { inside } from '../../../map/inside';
import { thing } from '../../../map/index.mjs';

const here = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8'), stories = new URL('../../../map/stories/', import.meta.url);
const THINGS = { StoreCore: 'core/iron_document/src/lib.rs#StoreCore', Document: 'core/iron_document/src/document.rs#Document', History: 'core/iron_document/src/lib.rs#History', Reactive: 'core/iron_document/src/graph.rs#Reactive', Programs: 'core/iron_document/src/programs.rs#Programs', LiveModels: 'src-ui/runtime/live_models.ts#LiveModels' };
export const tales = ['drag', 'late', 'click'].map((n) => story(n)), insides = ['change', 'unseen', 'formula'].map((n) => inside(n));
// Each cell's number is where it is in the list, the same in every recording.
const at = insides[0].at; if (insides.some((s) => JSON.stringify(s.at) !== JSON.stringify(at))) throw new Error('the cells have other numbers from story to story');
const slots = Object.fromEntries(Object.entries(at).map(([k, n]) => [`slot.${k}`, slot(n)]));
const told = `// Made by iron.ts from map/recorded.json and the source. Times in seconds; see map/told.ts.
export const tales = ${JSON.stringify(tales.map(({ clips, end, ...s }) => ({ ...s, signals: s.edges })))};
export const things = ${JSON.stringify(Object.fromEntries(Object.entries(THINGS).map(([k, ref]) => { const t = thing(ref); return [k, { name: t.name, file: t.file, of: t.fields.length }]; })))};
export const insides = ${JSON.stringify(insides.map(({ clips, end, ...s }) => s))};
`;
export const MODULES = { 'edge told': told, 'graph in time': here('in-time.module.js'), 'places of iron': here('places.module.js'), 'rooms of iron': here('rooms.module.js'), 'lines of iron': here('lines.module.js') };
const texts = readdirSync(stories).filter((f) => f.endsWith('.md')).sort().map((f) => [f.replace(/^\d+-|\.md$/g, '').replaceAll('-', ' '), readFileSync(new URL(f, stories), 'utf8')]);
/** What an agent would write: all of it, the texts too, in one transaction. What is there already is replaced. */
export const script = () => `const modules = ${JSON.stringify(MODULES)}, texts = ${JSON.stringify(texts)}, was = await iron.index();
const lines = (await Promise.all(was.narratives.map((n) => iron.narrative(n.id)))).flatMap((n) => n.line && texts.some(([name]) => name === n.name) ? [{ id: n.line }] : []);
const old = [...lines, ...was.compositions.filter((c) => c.name === 'iron'), ...was.narratives.filter((n) => texts.some(([name]) => name === n.name)), ...(await iron.source.list({ limit: 200 })).sources.filter((s) => s.kind === 'module' && s.name in modules)];
if (old.length) { const gone = await iron.tx(); for (const { id } of old) gone.delete(id); const r = await gone.commit('Take them out'); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 1500)); }
const tx = await iron.tx(); for (const n in modules) tx.createModule(n, modules[n]);
const page = tx.createComposition('iron'), inputs = { recording: tx.createParam(page, 'recording', 'drag') }, inner = { inside: tx.createParam(page, 'inside', 'change') };
for (const [name, moments, into] of ${JSON.stringify([...tales, ...insides].map((s) => [s.name, Object.fromEntries(s.clips.map((c) => [c.name, c.to])), 'at' in s]))}) (into ? inner : inputs)[name] = tx.createParam(page, name, 0, { names: moments, pace: 1 });
const model = tx.createCodeModel(page, { name: 'iron', inputs, source: ${JSON.stringify(here('edge.page.js'))} });
tx.createCodeModel(page, { name: 'inside the graph', inputs: inner, source: ${JSON.stringify(here('inside.page.js'))} });
for (const [name, [x, y, width, height]] of ${JSON.stringify(Object.entries({ ...places, ...rooms, ...slots }))}) tx.createNode(page, 'rect', { name, x, y, width, height, borderRadius: 10, fill: '#00000000' });
for (const [name, text] of texts) tx.createNarrative(name, text);
const r = await tx.commit('The canvas of Iron'); if (!r.ok || r.codeModels?.some((c) => c.error)) throw new Error(JSON.stringify(r).slice(0, 2000)); return { page: page.id, model: model.id };`;

declare const __iron: any;   // the page's
type Browser = { evaluate: <T, A>(f: (a: A) => T | Promise<T>, a: A) => Promise<T> };
export async function make(p: Browser) {
  const r = await p.evaluate((s) => __iron.code.run(s), script()); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 2000));
  return r.returned as { page: string; model: string };
}

if (import.meta.main) {
  const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
  try {
    const p = await browser.newPage(); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
    const { page, model } = await make(p); 
    // What was deleted stays in a document as long as it could come back by undo. The demo begins without a past.
    const doc = JSON.parse(await p.evaluate(() => __iron.save())), gone = new Set(Object.keys(doc.nodes).filter((n) => 'tombstoned' in doc.nodes[n]));
    for (const n of gone) delete doc.nodes[n];
    for (const of of Object.values(doc.facets) as Record<string, unknown>[]) for (const n of Object.keys(of)) if (gone.has(n)) delete of[n];
    doc.relations = doc.relations.filter((r: any) => !('tombstoned' in r || gone.has(r.from) || gone.has(r.to)));
    await p.evaluate((t) => __iron.load(t), JSON.stringify(doc)); writeFileSync(new URL('../demo.json', import.meta.url), await p.evaluate(() => __iron.save())); console.log(JSON.stringify({ page, model }));
  } finally { await browser.close(); }
}
