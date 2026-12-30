// The canvas of Iron, and the narratives that walk through it: one page, a clip on its timeline for each thing that happens, and a text for each story.
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/how-iron-works/iron.ts     puts it all into src-ui/demo/demo.json; needs a dev server
//   await make(page)     the same in the document that a browser's page (playwright) has open
import { createRequire } from 'node:module';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { places } from './places.module.js';
import { story } from '../../../map/told';
import { thing } from '../../../map/index.mjs';

const here = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8'), stories = new URL('../../../map/stories/', import.meta.url);
const THINGS = { StoreCore: 'core/iron_document/src/lib.rs#StoreCore', Document: 'core/iron_document/src/document.rs#Document', History: 'core/iron_document/src/lib.rs#History', Reactive: 'core/iron_document/src/graph.rs#Reactive', Programs: 'core/iron_document/src/programs.rs#Programs', LiveModels: 'src-ui/runtime/live_models.ts#LiveModels' };
const GAP = 1.5;
let from = 0;
export const tales = ['drag', 'late', 'click'].map((n) => { const s = story(n), at = from; from += s.end + GAP; return { ...s, from: at }; });
const told = `// Made by iron.ts from map/recorded.json and the source. Seconds; see map/told.ts.
export const tales = ${JSON.stringify(tales.map(({ clips, end, ...s }) => ({ ...s, signals: s.edges })))};
export const things = ${JSON.stringify(Object.fromEntries(Object.entries(THINGS).map(([k, ref]) => { const t = thing(ref); return [k, { name: t.name, file: t.file, line: t.line, of: t.fields.length }]; })))};
`;
export const MODULES = { 'edge told': told, 'graph in time': here('in-time.module.js'), 'places of iron': here('places.module.js') };
export const script = () => `const modules = ${JSON.stringify(MODULES)}; const old = [...(await iron.index()).compositions.filter((c) => c.name === 'iron' || c.name === 'how programs run'), ...(await iron.source.list({ limit: 200 })).sources.filter((s) => s.kind === 'module' && (s.name in modules || s.name.startsWith('edge ')))];
if (old.length) { const gone = await iron.tx(); for (const { id } of old) gone.delete(id); const r = await gone.commit('Take them out'); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 1500)); }
const tx = await iron.tx(); for (const n in modules) tx.createModule(n, modules[n]);
const page = tx.createComposition('iron'), at = tx.createParam(page, 'at', 0), model = tx.createCodeModel(page, { name: 'iron', inputs: { at }, source: ${JSON.stringify(here('edge.page.js'))} });
const shapes = {}; for (const [name, [x, y, width, height]] of ${JSON.stringify(Object.entries(places))}) shapes[name] = tx.createNode(page, 'rect', { name, x, y, width, height, borderRadius: 10, fill: '#00000000' });
const r = await tx.commit('The canvas of Iron'); if (!r.ok || r.codeModels?.some((c) => c.error)) throw new Error(JSON.stringify(r).slice(0, 2000)); return { page: page.id, model: model.id, at: at.id, shapes: Object.fromEntries(Object.entries(shapes).map(([k, n]) => [k, n.id])) };`;

/** Its clips, one after another, each with the seconds it goes through. */
export const clips = ({ page, at }: { page: string; at: string }) => { const all = tales.flatMap((s) => s.clips.map((c) => ({ ...c, from: s.from + c.from, to: s.from + c.to }))), r = (x: number) => +x.toFixed(2);
  return `<edit>${all.map((c, i) => `<clip in="${page}" id="$c${i}" name="${c.name}" start="${r(c.from)}" prop="let.value"><key t="0" value="${r(c.from)}" easing="linear"/><key t="${r(c.to - c.from)}" value="${r(c.to)}"/></clip><link from="$c${i}" to="${at}" rel="animates"/>`).join('')}</edit>`; };

/** The texts, with the names of clips and shapes made into ids. */
export const texts = (ids: { clips: Record<string, string>; shapes: Record<string, string> }) => readdirSync(stories).filter((f) => f.endsWith('.md')).sort().map((f) => {
  const id = (of: Record<string, string>, name: string) => of[name] ?? (() => { throw new Error(`${f}: nothing is called "${name}"`); })();
  return { name: f.replace(/^\d+-|\.md$/g, '').replaceAll('-', ' '), text: readFileSync(new URL(f, stories), 'utf8').replace(/\{clip="([^"]+)"/g, (_, n) => `{${id(ids.clips, n)}`).replace(/focus="([^"]+)"/g, (_, n: string) => `focus="${n.split(' ').map((x) => id(ids.shapes, x)).join(' ')}"`).replace(/:e\[([^\]]+)\]\{"([^"]+)"\}/g, (_, w, n) => `:e[${w}]{${id(ids.shapes, n)}}`) };
});

declare const __iron: any;   // the page's
type Browser = { evaluate: <T, A>(f: (a: A) => T | Promise<T>, a: A) => Promise<T> };
export async function make(p: Browser) {
  const done = (r: any) => { if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 2000)); return r; };
  const ids = done(await p.evaluate((s) => __iron.code.run(s), script())).returned, cut = done(await p.evaluate((x) => __iron.edit(x, 'One clip for each thing that happens'), clips(ids)));
  const names = Object.fromEntries(tales.flatMap((s) => s.clips).map((c, i) => [c.name, cut.aliases[`$c${i}`]])), all = texts({ clips: names, shapes: ids.shapes });
  const { narratives } = done(await p.evaluate(() => __iron.command({ op: 'narrative_list' }), null)), old = narratives.filter((n: any) => all.some((t) => t.name === n.name));
  if (old.length) done(await p.evaluate((x) => __iron.edit(x, 'Take the old texts out'), `<edit>${old.map((n: any) => `<delete id="${n.id}"/>`).join('')}</edit>`));
  for (const { name, text } of all) done(await p.evaluate(([name, markdown]) => __iron.command({ op: 'narrative_create', name, markdown, actor: 'human' }), [name, text]));
  return { ...ids, clips: names, texts: all };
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
