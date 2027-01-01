// The small trial of moving things by hand: one minute of a lesson, after 961 to 1018 s of 3Blue1Brown's "But what is the Fourier Transform? A visual introduction"
// (https://www.youtube.com/watch?v=spUNpyF58BY), in our own words and with our own drawings. Nothing of the film is here.
//   page.js      the page, as an agent made it that had only the guide to go by (its named parts are what the clips move)
//   winding.ts   the text, and what happens at its words: cues, each with its clips, on the page's timeline
//   BASE=http://localhost:5173/Ironfell/ bun src-ui/demo/winding/winding.ts      makes tests/fixtures/winding.json, which ?demo=winding opens
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { typeModule } from './type';

/** At `at` s into its cue, `thing` has `prop` go to `to` in `secs`. 0: at once. */
type Move = [at: number, secs: number, thing: string, prop: string, to: number | boolean, o?: { even?: true; from?: number }];
const P = 'param';
export const CUES: Record<string, Move[]> = {
  'the integral': [[0, 0.7, 'formula', 'framed', 1]],
  'the real thing': [[0, 0.7, 'name', 'drawn', 1]],
  'the centre': [[0, 2.05, 'looking', P, 1, { even: true }]],
  'an arrow': [[0, 0.6, 'arrow', 'opacity', 1], [0, 0.6, 'centre', 'opacity', 0.5]],
  'longer': [[0, 1.1, 'arrow', 'long', 4.4]],
  'wind three': [[0, 0.4, 'arrow', 'long', 1], [0.6, 0, 'whole', P, false], [0.6, 1.05, 'wound', P, 3]],
  'three arrows': [[0, 0.8, 'two-more', 'slid', 1]],
  'wind six': [[0, 0.7, 'two-more', 'opacity', 0], [0, 0.7, 'room', P, 6], [1.1, 1.6, 'wound', P, 6]],
  'six arrows': [[0, 1.1, 'five-more', 'slid', 1]],
  'make room': [[0, 0.15, 'strip', 'lit', 0], [0.15, 0.5, 'formula', 'division', 0], [0.15, 0.5, 'name', 'opacity', 0], [0.15, 0.95, 'formula', 'y', 0.74], [0.15, 0.95, 'strip', 'edge', 7.107], [0.15, 0.95, 'five-more', 'opacity', 0]],
  'in step': [[0, 2, 'winding', P, 2, { even: true }]],
  'goes on': [[0, 1.6, 'wound', P, 12]],
  'it grows': [[0, 2.2, 'arrow', 'long', 12]],
  'two beats': [[0, 0.6, 'beats', 'drawn', 1]],
  'two turns': [[0, 1.2, 'two', 'moved', 1]],
  'the average': [[0, 1, 'arrow', 'long', 6]],
  'the sum': [[0, 1.05, 'arrow', 'long', 12]],
  'hold it longer': [[0, 0, 'arrow', 'long', 1], [0, 0, 'beats', 'drawn', 0], [0, 1.5, 'wound', P, 12, { from: 6 }]],
  'a higher peak': [[0, 2.2, 'arrow', 'long', 12], [2.3, 0.5, 'beats', 'drawn', 1]],
};
const TEXT = `# The transform itself

::view[The signal above, and wound round zero below.]{show="The transform"}

Strike out the division by the length of time. [What is left, the integral alone,](the integral) is [the real thing.](the real thing)

## A sum, and no longer an average

What does that do to the picture? [The centre of mass](the centre) is [an arrow from zero.](an arrow) Without the division [the arrow is longer,](longer) by as many times as there are seconds in the signal.

So [wind up three seconds of it,](wind three) and the transform is [three of these arrows, one behind the other.](three arrows) [Wind up six,](wind six) and it is [six of them.](six arrows)

[Make room for more,](make room) and [wind in step with the signal,](in step) at two turns a second. However long [the signal goes on,](goes on) the centre does not move at all. [But the transform grows with every second](it grows) that the note is held.

Why does it stay put? The signal has [two beats in each second,](two beats) and [two is how often we wind.](two turns) Each turn runs over the one before. [The average of them](the average) is that of one; [only the sum knows how many there were.](the sum) [Hold the note longer](hold it longer) and [the peak at its frequency is higher.](a higher peak)`;

declare const __iron: any;
const read = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8'), names = ['stage', 'machine', 'complex', 'things'], lib = Object.fromEntries(names.map((n) => [n, read(`lib/${n}.module.js`)])), page = read('page.js');
const { chromium } = createRequire(new URL('../../../.claude/skills/run-iron/package.json', import.meta.url))('playwright-core');
const browser = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
try {
  const p = await browser.newPage(); await p.goto((process.env.BASE || 'http://localhost:5173/Ironfell/') + '?demo'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
  await p.evaluate(async () => { const { schema } = JSON.parse(await __iron.save()); await __iron.load(JSON.stringify({ schema, next_ids: {}, next_rels: {}, version: 0, nodes: {}, facets: {}, relations: [] })); });
  const run = async (code: string) => { const r: any = await p.evaluate((c: string) => __iron.code.run(c), code); if (!r.ok || r.returned?.ok === false) throw new Error(JSON.stringify(r).slice(0, 2500)); return r.returned; };
  await run(`const modules = ${JSON.stringify({ 'computer modern': typeModule([...Object.values(lib), page]), ...lib })}; const tx = await iron.tx(); for (const n in modules) tx.createModule(n, modules[n]); return await tx.commit('kit');`);
  await run(page);
  // What can be moved, by name: its id, and what each of its settings is at first.
  const is = async (): Promise<{ id: string; type: string; name: string; page: string }[]> => p.evaluate(async () => (await __iron.command({ op: 'doc_find', query_json: '{"all":true}' })).nodes);
  const all = await is(), home = all.find((n) => n.type === 'composition' && n.name === 'The transform')!.id, by = new Map(all.filter((n) => n.type === 'entity' || n.type === 'let').map((n) => [n.name, n.id])), pictures = new Map(all.filter((n) => n.type === 'use').map((n) => [n.name, n.id]));
  // A part has two halves: what it is holds its settings, and its picture on the page how it is seen.
  const holder = (thing: string, prop: string) => (prop === 'opacity' ? pictures : by).get(thing)!;
  const at: Record<string, number | boolean> = {}, edit = (xml: string) => p.evaluate((x: string) => __iron.edit(x), xml).then((r: any) => { if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 2000)); return r; });
  const leafOf = (prop: string) => prop === P ? 'let.value' : prop === 'opacity' ? 'appearance.opacity' : `args.${prop}`;
  // A clip moves only what is written on the thing itself, so what it has from its component is written there first.
  const firsts = await run(`const d = {}; for (const m of (await iron.index()).params) d[m.name] = m.value; return d;`);
  const written: [string, object][] = [], start: Record<string, number | boolean> = { 'formula framed': 0, 'formula y': 2.74, 'formula division': 1, 'name drawn': 0, 'arrow long': 1, 'arrow opacity': 0, 'two-more slid': 0, 'five-more slid': 0, 'strip lit': 1, 'strip edge': 1.378, 'beats drawn': 0, 'two moved': 0 };
  for (const moves of Object.values(CUES)) for (const [, , thing, prop] of moves) {
    const key = `${thing} ${prop}`; if (!by.has(thing)) throw new Error(`no ${thing}`); if (key in at) continue;
    at[key] = prop === P ? firsts[thing] : start[key] ?? 1; if (at[key] === undefined) throw new Error(`${key} is nothing at first`);
    if (prop !== P) written.push([holder(thing, prop), { [prop === 'opacity' ? prop : leafOf(prop)]: at[key] }]);
  }
  await run(`const tx = await iron.tx(); for (const [id, v] of ${JSON.stringify(written)}) tx.set(id, v); return await tx.commit('what is moved');`);
  const timeline = (await edit(`<edit><timeline in="${home}" id="$t" name="timeline"/></edit>`)).aliases.$t;
  let n = 0; const links: string[] = [];
  const cues = Object.entries(CUES).map(([name, moves], i) => `<cue in="${timeline}" id="$cue${i}" name="${name}" start="${i ? 0.5 : 0.3}">${moves.map(([a, secs, thing, prop, to, o]) => {
    const key = `${thing} ${prop}`, from = o?.from ?? at[key], clip = `$m${n++}`; at[key] = to; links.push(`<link from="${clip}" to="${holder(thing, prop)}" rel="animates"/>`);
    return `<clip id="${clip}" name="${key.replace(` ${P}`, '')}" start="${a}" prop="${leafOf(prop)}">${secs ? `<key t="0" value="${from}" easing="${o?.even ? 'linear' : 'ease_in_out'}"/><key t="${secs}" value="${to}"/>` : `<key t="0" value="${to}"/>`}</clip>`;
  }).join('')}</cue>`).join('');
  const made = await edit(`<edit>${cues}${links.join('')}</edit>`), ids = Object.keys(CUES).map((c, i) => [c, made.aliases[`$cue${i}`]]);
  const words = TEXT.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, w, c) => { const id = ids.find(([n]) => n === c)?.[1]; if (!id) throw new Error(`no cue ${c}`); return `:e[${w}]{${id}}`; });
  const text: any = await p.evaluate((markdown: string) => __iron.command({ op: 'narrative_create', name: 'The transform itself', markdown, actor: 'human' }), words); if (!text.ok) throw new Error(JSON.stringify(text));
  writeFileSync(new URL('../../../tests/fixtures/winding.json', import.meta.url), await p.evaluate(() => __iron.save()));
  console.log(`${ids.length} cues, ${n} clips`, JSON.stringify((await p.evaluate(() => __iron.command({ op: 'clock_read' }))).end));
} finally { await browser.close(); }
