// The canvas "iron" of the demo and the narratives that walk through it (src-ui/demo/how-iron-works/iron.ts). BASE. Of every moment: each value
// is what was recorded and fits where it stands. Of every text: its words play a clip that is there, and together they play all of a story.
// Then with a hand: scrolling plays, back and forth, stepping and pressing too, what is played is in sight, and nothing is written.
import { createRequire } from 'node:module';
import { tales } from '../../../src-ui/demo/how-iron-works/iron.ts';
const { chromium } = createRequire(import.meta.url)('playwright-core');
declare const __iron: any, __narrative: any, __dock: any;
const BASE = process.env.IRON_URL || process.env.BASE || 'http://localhost:5185/Ironfell/', problems: string[] = [];
const say = (wrong: string[], what: string) => { console.log(`${wrong.length ? 'FAIL' : 'ok  '} ${what}${wrong.length ? `: ${wrong.length} wrong, ${wrong.slice(0, 6).join('; ')}` : ''}`); if (wrong.length) problems.push(what); };
const b = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: 1680, height: 1000 } }); p.on('pageerror', (e: Error) => problems.push(`page error: ${e.message}`));
await p.goto(BASE + '?demo&layout=default'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
const run = async (c: string) => { const r = await p.evaluate((c: string) => __iron.code.run(c), c); if (!r.ok) throw Error(JSON.stringify(r).slice(0, 900)); return r.returned; };
const command = (c: object) => p.evaluate((c: object) => __iron.command(c), c);

// Every moment, from the content alone.
const moments = tales.flatMap((s) => { const times = [...new Set(s.events.flatMap((e) => [e.t + e.d / 2, e.t + e.d]))].filter((_, i) => i % 3 === 0); return [...times, s.end].map((t) => { const holds = { ...s.rest } as Record<string, string>; for (const e of s.events) if (e.set && e.t <= t + 0.002) holds[e.set] = e.to!; return { at: s.from + t + 0.002, title: s.title, holds }; }); });
const page = await run(`const i = await iron.index(), page = i.compositions.find((c) => c.name === 'iron').id; return { page, model: i.codeModels.find((m) => m.composition === page).id };`);
const seen = await run(`const t = await iron.trial('${page.model}'), wrong = [], ruler = await iron.trial({ source: 'defineModel(({ of }, ui) => ({ outputs: { w: () => ui.measure(of().content, of()).width }, scene: [] }))' }, { inputs: { of: { content: '' } } }), known = new Map();
  const wide = (s) => { const of = { content: s.content, fontSize: s.fontSize, fontWeight: s.fontWeight ?? 400 }, k = JSON.stringify(of); if (!known.has(k)) known.set(k, ruler.set({ of }).outputs.w); return known.get(k); };
  for (const { at, title, holds } of ${JSON.stringify(moments)}) { t.set({ at }); const say = (x) => wrong.push(title + ' ' + at.toFixed(1) + ' ' + x), s = t.shapes, o = t.outputs;
    for (const k in holds) if (o.holds[k] !== holds[k]) say(k + ' is ' + o.holds[k] + ' and not ' + holds[k]);
    for (const [key, x] of Object.entries(s)) if (key.endsWith(' value') && x.content) { const box = s[key.slice(0, -6)], left = x.textAnchor === 'middle' ? x.x - wide(x) / 2 : x.x; if (left < box.x + 2 || left + wide(x) > box.x + box.width - 2) say(key + ' sticks out: ' + x.content); }
  } return wrong;`);
say(seen, `${moments.length} moments of ${tales.length} stories hold what was recorded, and every value fits`);

const { narratives } = await command({ op: 'narrative_list' }), played = new Map<string, string[]>(), loose: string[] = [];
for (const { name } of narratives.filter((n: any) => n.name !== 'tour')) for (const block of (await command({ op: 'narrative_read', source: name })).blocks) for (const m of block.marks) {
  if (m.stale || ['mention', 'go'].includes(m.type) && !m.target) loose.push(`${name}: ${block.text.slice(m.start, m.end)}`);
  if (m.type === 'go') { played.set(name, [...(played.get(name) ?? []), m.label]); if (!m.focus) loose.push(`${name}: nothing to see for ${m.label}`); }
}
say(loose, 'every word that points at something finds it');
const told = [...played.values()].flat();
say([...tales.flatMap((s) => s.clips.map((c) => c.name)).filter((c) => !told.includes(c)).map((c) => `${c} is told nowhere`), ...[...played].filter(([, cs]) => cs.some((c, i) => i && told.indexOf(c) < told.indexOf(cs[i - 1]))).map(([n]) => `${n} is out of order`)], `${told.length} moves play every clip once, in order`);

// With a hand, in the app.
const hand: string[] = [], check = (ok: unknown, what: string) => { if (!ok) hand.push(what); }, name = 'a slider is dragged';
const panel: string = await p.evaluate((n: string) => { const x = __dock.panels.find((p: any) => p.params?.spec?.source === n); x.api.setActive(); return x.id; }, name);
await p.waitForFunction((n: string) => [...__narrative.values()].some((x: any) => x.source() === n && x.moves().of), name);
const key = await p.evaluate((n: string) => [...__narrative.entries()].find(([, x]: any) => x.source() === n)[0], name), version = (await command({ op: 'version' })).version;
const now = async () => { const c = await command({ op: 'clock_read' }), m = await p.evaluate((k: string) => __narrative.get(k).moves(), key); return { t: c.t, playing: c.playing, page: c.page_name, at: m.at }; };
const clip = (n: number) => tales[0].clips[n], stands = async (n: number, what: string) => { let q; do { await p.waitForTimeout(200); q = await now(); } while (q.playing); check(q.at === n && q.page === 'iron' && Math.abs(q.t - (n < 0 ? 0 : clip(n).to)) < 0.01, `${what}: move ${q.at} at ${q.t.toFixed(2)} of ${q.page}`); };
const words = p.locator(`[data-panel-id="${panel}"] .nb-go, .narrative .nb-go`), scroller = p.locator('.narrative .scroll:visible').first(), box = (await scroller.boundingBox())!;
await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
/** Scrolls until move n stands just over the line that is read. */
const scroll = async (n: number) => { const parts = await p.evaluate(([k, n]: any) => { const el = __narrative.get(k).editor().moves()[n].parts[0], r = el.closest('.scroll').getBoundingClientRect(); return el.getBoundingClientRect().bottom - r.top - r.height * 0.42; }, [key, n]); await p.mouse.wheel(0, parts + 4); };
await scroll(0); await stands(0, 'scrolling to the first words plays them'); await scroll(1); await stands(1, 'and to the next');
await scroll(0); await stands(0, 'scrolling back stands at the end of the words before');
await words.nth(2).click(); await stands(2, 'a press on words plays them');
const view = await command({ op: 'view_camera', panel: await p.evaluate(() => __dock.panels.find((p: any) => p.id === 'iron').id) });
check(view.ok && view.zoom < 1 && view.x > 600, `what is played is in sight: ${JSON.stringify(view)}`);
await p.getByLabel('One step on').first().click(); await stands(3, 'one step on'); await p.getByLabel('One step back').first().click(); await stands(2, 'one step back');
check((await command({ op: 'version' })).version === version, 'reading writes nothing');
say(hand, 'a hand can read it: scroll, press and step, forth and back');
await b.close(); console.log(problems.length ? `FAIL ${problems.join('; ')}` : 'PASS iron map'); process.exit(problems.length ? 1 : 0);
