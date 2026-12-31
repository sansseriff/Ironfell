// The canvas "iron" of the demo and the narratives that walk through it (src-ui/demo/how-iron-works/iron.ts). BASE. Of every moment: each value
// is what was recorded and fits where it stands. Of every text: its steps find what they speak of, and go through all moments of a story, in order.
// Then with a hand: scrolling, pressing, stepping, dragging along the words and the timeline of steps, forth and back. Nothing is written.
// Last what an agent does: a page and its text in one transaction, a change that goes on over other steps, and pictures of steps before the commit.
import { createRequire } from 'node:module';
import { insides, tales } from '../../../src-ui/demo/how-iron-works/iron.ts';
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
const moments = tales.flatMap((s) => { const times = [...new Set(s.events.flatMap((e) => [e.t + e.d / 2, e.t + e.d]))].filter((_, i) => i % 3 === 0); return [...times, s.end].map((t) => { const holds = { ...s.rest } as Record<string, string>; for (const e of s.events) if (e.set && e.t <= t + 0.002) holds[e.set] = e.to!; return { at: t + 0.002, title: s.name, holds }; }); });
// Of the inside, only once all that was set has arrived: a cell on its way to another height stands between two.
const rooms = insides.flatMap((s) => [...new Set(s.events.map((e) => e.t + 0.36)), s.end].map((t) => { const holds = { ...s.rest } as Record<string, string>; for (const e of s.events) if (e.set && e.t <= t) holds[e.set] = e.to!; return { at: t, title: s.name, holds, moving: s.events.some((e) => e.set?.endsWith('.height') && e.t <= t && t < e.t + 0.36) }; }).filter((m) => !m.moving));
const page = await run(`const i = await iron.index(), page = i.compositions.find((c) => c.name === 'iron').id, at = (n) => i.codeModels.find((m) => m.composition === page && m.name === n).id; return { page, model: at('iron'), inside: at('inside the graph') };`);
const seen = await run(`const t = await iron.trial('${page.model}'), wrong = [], ruler = await iron.trial({ source: 'defineModel(({ of }, ui) => ({ outputs: { w: () => ui.measure(of().content, of()).width }, scene: [] }))' }, { inputs: { of: { content: '' } } }), known = new Map();
  const wide = (s) => { const of = { content: s.content, fontSize: s.fontSize, fontWeight: s.fontWeight ?? 400 }, k = JSON.stringify(of); if (!known.has(k)) known.set(k, ruler.set({ of }).outputs.w); return known.get(k); };
  for (const { at, title, holds } of ${JSON.stringify(moments)}) { t.set({ recording: title, [title]: at }); const say = (x) => wrong.push(title + ' ' + at.toFixed(1) + ' ' + x), s = t.shapes, o = t.outputs;
    for (const k in holds) if (o.holds[k] !== holds[k]) say(k + ' is ' + o.holds[k] + ' and not ' + holds[k]);
    for (const [key, x] of Object.entries(s)) if (key.endsWith(' value') && x.content) { const box = s[key.slice(0, -6)], left = x.textAnchor === 'middle' ? x.x - wide(x) / 2 : x.x; if (left < box.x + 2 || left + wide(x) > box.x + box.width - 2) say(key + ' sticks out: ' + x.content); }
  } 
  // The inside of the graph: the list says what the graph has, names are in the buckets of the cells that say they wait, and each stands over its height.
  const g = await iron.trial('${page.inside}'), column = (h) => 560 + 490 * h;
  for (const { at, title, holds } of ${JSON.stringify(rooms)}) { g.set({ inside: title, [title]: at }); const say = (x) => wrong.push(title + ' ' + at.toFixed(1) + ' ' + x), s = g.shapes, o = g.outputs.holds, names = Object.keys(o).filter((k) => k + '.height' in o);
    for (const k in holds) if (o[k] !== holds[k]) say(k + ' is ' + o[k] + ' and not ' + holds[k]);
    if (o.lowest !== '–' && !s.lowest.d.startsWith('M' + (column(+o.lowest) - 11) + ' ')) say('the arrow for lowest is at ' + s.lowest.d);
    for (const c of names) { const box = s['cell ' + c], h = +o[c + '.height'], waits = [0, 1, 2, 3].filter((b) => o['bucket.' + b].split(', ').includes(c));
      if (c !== 'a' && c !== 'b' && Math.abs(box.x + box.width / 2 - column(h)) > 0.5) say(c + ' stands beside its height'); if (waits.length > 1 || (waits.length && waits[0] !== h)) say(c + ' waits in ' + waits); if (waits.length && !o[c + '.flags'].includes('QUEUED')) say(c + ' waits and does not say so'); }
  } return wrong;`);
say(seen, `${moments.length + rooms.length} moments of ${tales.length + insides.length} stories hold what was recorded, and every value fits`);

const { narratives } = await command({ op: 'narrative_list' }), loose: string[] = [], told: string[] = [];
for (const { name } of narratives.filter((n: any) => n.name !== 'tour')) {
  const { steps, changes, blocks } = await command({ op: 'narrative_read', source: name });
  loose.push(...steps.flatMap((s: any) => s.errors.map((e: string) => `${name}: ${e}`)), ...blocks.flatMap((b: any) => b.marks.filter((m: any) => m.stale).map((m: any) => `${name}: ${b.text.slice(m.start, m.end)}`)));
  const { markdown } = await command({ op: 'narrative_markdown', source: name, ids: false }) as { markdown: string };
  loose.push(...[...markdown.matchAll(/:go\[(.*?)\]\{([^}]*)\}/g)].filter((m) => !/ focus=/.test(m[2])).map((m) => `${name}: ${m[1]} brings nothing into sight`));
  told.push(...changes.filter((c: any) => c.end > c.start).map((c: any) => `${c.what}: ${c.to}`));
}
say(loose, 'every word that points at something finds it');
const all = [...tales, ...insides], of = (n: string) => told.filter((x) => x.startsWith(`${n}: `)).join(); 
say(all.filter((s) => of(s.name) !== s.clips.map((c) => `${s.name}: ${c.name}`).join()).map((s) => `${s.name}: ${of(s.name)}`), `${told.length} steps go through every moment once, in order`);

// With a hand, in the app.
const hand: string[] = [], check = (ok: unknown, what: string) => { if (!ok) hand.push(what); }, name = 'a slider is dragged';
const panel: string = await p.evaluate((n: string) => { const x = __dock.panels.find((p: any) => p.params?.spec?.source === n); x.api.setActive(); return x.id; }, name);
await p.waitForFunction((n: string) => [...__narrative.values()].some((x: any) => x.source() === n && x.steps().of), name);
const key = await p.evaluate((n: string) => [...__narrative.entries()].find(([, x]: any) => x.source() === n)[0], name), version = (await command({ op: 'version' })).version;
const drag = await run(`return (await iron.index()).params.find((x) => x.name === 'drag').id;`);
const now = async () => { const [r, at] = await Promise.all([command({ op: 'leaf_json', nodes: [drag], leaf: 'let.value' }), p.evaluate((k: string) => __narrative.get(k).steps().at, key)]); return { v: Object.values(r as Record<string, number>)[0], at }; };
const moment = (n: number) => n < 0 ? 0 : tales[0].clips[n].to;
/** The reader comes to step n, and the recording to its moment. */
const comes = async (n: number, what: string) => { let q = await now(); for (let i = 0; i < 50 && !(q.at === n && Math.abs(q.v - moment(n)) < 0.01); i++) { await p.waitForTimeout(150); q = await now(); } check(q.at === n && Math.abs(q.v - moment(n)) < 0.01, `${what}: step ${q.at} at ${q.v}, not ${n} at ${moment(n)}`); };
const words = p.locator('[data-step]:visible'), scroller = p.locator('.narrative .scroll:visible').first(), box = (await scroller.boundingBox())!;
await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
/** Scrolls until step n stands just over the line that is read. */
const scroll = async (n: number) => { const by = await p.evaluate(([k, n]: any) => { const el = __narrative.get(k).editor().parts()[n][0], r = el.closest('.scroll').getBoundingClientRect(); return el.getBoundingClientRect().bottom - r.top - r.height * 0.42; }, [key, n]); await p.mouse.wheel(0, by + 4); };
await scroll(0); await comes(0, 'scrolling to the first words goes through them'); await scroll(1); await comes(1, 'and to the next');
await scroll(0); await comes(0, 'scrolling back stands at the end of the words before');
const at = async (n: number, far: number) => { const r = (await words.and(p.locator(`[data-step="${n}"]`)).first().boundingBox())!; return [r.x + r.width * far, r.y + 8] as const; };
await p.mouse.click(...await at(2, 0.5)); await comes(2, 'a press on words goes through them');
const view = await command({ op: 'view_camera', panel: await p.evaluate(() => __dock.panels.find((p: any) => p.id === 'iron').id) });
check(view.ok && view.zoom < 1 && view.x > 600, `what is spoken of is in sight: ${JSON.stringify(view)}`);
await p.getByLabel('One step on').first().click(); await comes(3, 'one step on'); await p.getByLabel('One step back').first().click(); await comes(2, 'one step back');
// Along the words of step 3: the recording is where the pointer is, and stays there.
await p.mouse.move(...await at(3, 0.05)); await p.mouse.down(); await p.mouse.move(...await at(3, 0.3), { steps: 5 }); await p.waitForTimeout(250); const a = await now();
await p.mouse.move(...await at(3, 0.6), { steps: 5 }); await p.waitForTimeout(250); const c = await now(); await p.mouse.move(...await at(3, 0.3), { steps: 5 }); await p.waitForTimeout(250); const again = await now(); await p.mouse.up();
check(a.v > moment(2) && c.v > a.v + 0.5 && c.v < moment(3) && Math.abs(again.v - a.v) < 0.02, `along the words, forth and back: ${a.v}, ${c.v}, ${again.v}`);
// The timeline of steps: its ruler, and the arrow keys over it.
const ruler = p.locator('[data-steps-timeline] .ruler'), cells = (await ruler.boundingBox())!, w = cells.width / 11;
await p.mouse.click(cells.x + w * 4.2, cells.y + 10); await comes(4, 'a press on the ruler goes to its step');
await p.keyboard.press('ArrowRight'); await comes(5, 'an arrow key goes a step on'); await p.keyboard.press('ArrowLeft'); await comes(4, 'and one back');
await p.keyboard.press('ArrowDown'); await comes(5, 'another goes through the next paragraph'); await p.keyboard.press('Home'); await comes(-1, 'Home is before the first');
// Seconds and back: the switch stays where it is, on both sides.
const side = (n: string) => p.getByRole('radio', { name: n, exact: true }), stood = JSON.stringify(await side('Steps').boundingBox());
await side('Seconds').click(); await ruler.waitFor({ state: 'detached' }); check(JSON.stringify(await side('Steps').boundingBox()) === stood, 'the switch to seconds stays in its place');
await side('Steps').click(); check(await ruler.isVisible(), 'and leads back to the steps');
check((await command({ op: 'version' })).version === version, 'reading writes nothing');
say(hand, 'a hand can read it: scroll, press, step, drag along the words and the ruler, forth and back');

const made = await run(`const tx = await iron.tx(), page = tx.createComposition('Ball');
tx.createNode(page, 'rect', { name: 'ball', x: 0, y: 100, width: 60, height: 60, borderRadius: 30, fill: '#4e79a7' });
const text = tx.createNarrative('A ball', ${JSON.stringify('# A ball\n\n::view{show=Ball}\n\n:go[It starts to roll.]{ball.x=400 over=stops}\n\nOn its way :go[it turns red.]{ball.fill=#e15759}\n\n:go[Then it stops.]{as=stops}')});
const look = await tx.preview({ shots: [0, 1, 2, 3].map((step) => ({ source: page, region: [-40, 60, 500, 200], narrative: text, step })) }), done = await tx.commit('A ball'), read = await iron.narrative('A ball');
const bad = await iron.tx(); bad.createNarrative('Wrong', '::view{show=Ball}\\n\\n:go[x]{bal.x=3}');
return { look: look.ok ? look.shots.map((s) => s.pixels.differsBounds[0]) : look, done: done.ok, read, bad: await bad.commit('Wrong') };`);
const agent: string[] = [], [s0, s1, s2, s3] = made.look;
if (!(made.done && s0 < s1 && s1 < s2 && s2 < s3)) agent.push(`the ball rolls on from picture to picture: ${JSON.stringify(made.look).slice(0, 700)}`);
if (JSON.stringify(made.read.changes) !== '[{"what":"ball.x","to":"400","steps":[1,3]},{"what":"ball.fill","to":"#e15759","steps":[2,2]}]') agent.push(JSON.stringify(made.read));
if (made.bad.ok || !/nothing on the page is called "bal"/.test(made.bad.errors[0])) agent.push(`a wrong name: ${JSON.stringify(made.bad)}`);
say(agent, 'an agent writes a page and its text at once, sees any step before it commits, and hears of a wrong name');
await b.close(); console.log(problems.length ? `FAIL ${problems.join('; ')}` : 'PASS iron map'); process.exit(problems.length ? 1 : 0);
