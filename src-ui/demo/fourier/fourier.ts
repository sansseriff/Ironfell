// A lesson in steps: what the Fourier transform is, after the film "But what is the Fourier Transform? A visual introduction" by 3Blue1Brown
// (https://www.youtube.com/watch?v=spUNpyF58BY), told in other words and drawn with this folder's own programs.
// A chapter is a folder: page.js (the program that draws it), inputs.json (what its steps can change) and told.md (the text with its steps).
// In told.md a step may begin with @12.5-14 (not a ::view, which takes no time): from when to when it happens in the film, in seconds. That is for check.ts and film.ts, which set the two side by
// side, and for nobody else: the document gets the text without it.
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/fourier/fourier.ts     makes the document fourier.json, which ?demo=fourier opens; needs a dev server
//   await make(page, [names])     puts the lesson, or some chapters of it, into the document that a browser's page (playwright) has open
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { typeModule } from './type';

const read = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8'), files = (d: string) => readdirSync(new URL(d, import.meta.url)).filter((f) => !f.startsWith('.')).sort();
type Input = number | string | boolean | { value: number | string | boolean; pace?: number; names?: Record<string, number | string> };
export type Time = [from: number, to: number] | null;
export type Chapter = { name: string; page: string; inputs: Record<string, Input>; source: string; told: string; times: Time[] };

export const chapters = (only?: string[]): Chapter[] => files('chapters/').filter((d) => (!only || only.some((o) => d.includes(o))) && existsSync(new URL(`chapters/${d}/told.md`, import.meta.url))).map((d) => {
  const at = `chapters/${d}/`, times: Time[] = [];
  const told = read(at + 'told.md').replace(/(::?:?(?:go\[(?:[^\]\\]|\\.)*\]|step(?:\[[^\]]*\])?|view(?:\[[^\]]*\])?))\{([^}]*)\}/g, (_, what: string, set: string) => {
    const t = set.match(/^@([\d.]+)-([\d.]+)\s*/); if (!what.startsWith('::view')) times.push(t ? [+t[1], +t[2]] : null); return `${what}{${set.slice(t?.[0].length ?? 0)}}`;
  });
  const wrong = times.findIndex((t, i) => t && (t[1] < t[0] || times.slice(0, i).some((u) => u && u[1] > t[0] + 1e-6))); if (wrong >= 0) throw new Error(`${d}: step ${wrong + 1}, at ${times[wrong]}, begins before those ahead of it are done`);
  return { name: d, page: `fourier-${d.replace(/^\d+-/, "")}`, inputs: JSON.parse(read(at + 'inputs.json')), source: read(at + 'page.js'), told, times };
});
const libraries = () => Object.fromEntries(files('lib/').map((f) => [f.replace('.module.js', ''), read('lib/' + f)]));
export const LESSON = 'What the Fourier transform is';

/** All of it as an agent would write it: modules, pages and the text in one transaction. What is there already is replaced. */
export function script(all: Chapter[], name = LESSON) {
  const lib = libraries(), modules = { 'computer modern': typeModule([...Object.values(lib), ...all.map((c) => c.source)]), ...lib };
  return `const modules = ${JSON.stringify(modules)}, chapters = ${JSON.stringify(all.map(({ times, ...c }) => c))}, name = ${JSON.stringify(name)}, was = await iron.index();
const lines = (await Promise.all(was.narratives.filter((n) => n.name === name).map((n) => iron.narrative(n.id)))).flatMap((n) => n.line ? [{ id: n.line }] : []);
const old = [...lines, ...was.compositions.filter((c) => chapters.some((x) => x.page === c.name)), ...was.narratives.filter((n) => n.name === name), ...(await iron.source.list({ limit: 200 })).sources.filter((s) => s.kind === 'module' && s.name in modules)];
if (old.length) { const gone = await iron.tx(); for (const { id } of old) gone.delete(id); const r = await gone.commit('Take the lesson out'); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 1500)); }
const tx = await iron.tx(); for (const n in modules) tx.createModule(n, modules[n]);
for (const c of chapters) {
  const page = tx.createComposition(c.page), inputs = {}; tx.set(page, { background: 'custom', background_color: '#000000' }); tx.createNode(page, 'rect', { name: 'screen', x: 0, y: 0, width: 1600, height: 900, fill: '#000000' });
  for (const [n, v] of Object.entries(c.inputs)) { const o = typeof v === 'object' ? v : { value: v }; inputs[n] = tx.createParam(page, n, o.value, { names: o.names, pace: o.pace }); }
  tx.createCodeModel(page, { name: 'picture', inputs, source: c.source });
}
const text = tx.createNarrative(name, chapters.map((c) => c.told).join('\\n\\n'));
const r = await tx.commit(name); if (!r.ok || r.codeModels?.some((c) => c.error)) throw new Error(JSON.stringify(r).slice(0, 3000)); return { text: text.id, without: r.stepsWithoutWords };`;
}

declare const __iron: any;   // the page's
type Browser = { evaluate: <T, A>(f: (a: A) => T | Promise<T>, a: A) => Promise<T> };
export type Made = { text: string; steps: { id: string; time: Time; words: string }[] };
export async function make(p: Browser, only?: string[], name = LESSON): Promise<Made> {
  const all = chapters(only); if (!all.length) throw new Error(`no chapter ${only}`);
  const r: any = await p.evaluate((s) => __iron.code.run(s), script(all, name)); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 3000));
  const told: any = await p.evaluate((s) => __iron.command({ op: 'narrative_read', source: s }), r.returned.text), times = all.flatMap((c) => c.times);
  const bad = told.steps.flatMap((s: any, i: number) => s.errors.map((e: string) => `step ${i + 1} at ${times[i]}: ${e}`)); if (bad.length) throw new Error(`${bad.length} steps with errors:\n${bad.slice(0, 20).join('\n')}`);
  if (told.steps.length !== times.length) throw new Error(`${told.steps.length} steps in the document, ${times.length} in the files`);
  return { text: r.returned.text, steps: told.steps.map((s: any, i: number) => ({ id: s.id, time: times[i], words: s.words ?? '' })) };
}
/** Where a reader of the lesson is at a second of the film: in the last step that had begun by then, so far through it. */
export const placeAt = (steps: Made['steps'], t: number) => { let n = -1; steps.forEach((s, i) => { if (s.time && s.time[0] <= t) n = i; }); if (n < 0) return null; const [a, b] = steps[n].time!; return { step: steps[n].id, n, far: b > a ? Math.min(1, (t - a) / (b - a)) : 1 }; };

if (import.meta.main) {
  const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
  const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
  try {
    const p = await browser.newPage(); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
    // A document with nothing in it, and then the lesson.
    await p.evaluate(async () => { const { schema } = JSON.parse(await __iron.save()); await __iron.load(JSON.stringify({ schema, next_ids: {}, next_rels: {}, version: 0, nodes: {}, facets: {}, relations: [] })); });
    const made = await make(p); writeFileSync(new URL('../fourier.json', import.meta.url), await p.evaluate(() => __iron.save())); console.log(`${made.steps.length} steps`);
  } finally { await browser.close(); }
}
