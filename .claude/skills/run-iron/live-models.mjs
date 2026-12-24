// The doublet demo with its six models as they are, then as live ones (tests/fixtures/live): the same pictures at
// rest, in a drag and after an undo; a button; a hidden page; a model that never ends. BASE, DPR.
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.BASE || 'http://localhost:5185/Ironfell/', DPR = +(process.env.DPR || 1);
const root = new URL('../../../', import.meta.url).pathname, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SIX = ['7c', '7j', '7q', '7x', '84', '8J'];
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [];
const say = (ok, what) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`); if (!ok) problems.push(what); };

async function open(live) {
  const p = await b.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: DPR });
  p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
  p.on('console', (m) => { if (/panicked/.test(m.text())) problems.push(m.text().slice(0, 300)); });
  await p.goto(BASE + '?demo&layout=default');
  await p.waitForFunction(() => globalThis.__documentOpened && globalThis.__dock);
  await sleep(800);
  await p.evaluate(() => __dock.getPanel('tour')?.api.close());
  const src = Object.fromEntries((live ? SIX : []).map((i) => ['#' + i, readFileSync(`${root}tests/fixtures/live/${i}.js`, 'utf8')]));
  const ids = await p.evaluate(async (src) => {
    const d = JSON.parse(await __iron.save());
    for (const n in src) Object.assign(d.facets.query[n], { model: 'code:live', source: src[n] });
    await __iron.load(JSON.stringify(d));
    const page = (name) => Object.keys(d.nodes).find((k) => d.nodes[k].ty === 'composition' && d.facets.name[k]?.text === name);
    return ['achromatic doublet', 'heatsink'].map((n) => __dock.panels.find((p) => p.params?.spec?.source === page(n)).id);
  }, src);
  const show = async (i) => { await p.evaluate((i) => __dock.getPanel(i).api.setActive(), ids[i]); await sleep(900); };
  await sleep(1200);
  await show(0);
  const box = await p.locator(`[data-panel-id="${ids[0]}"]`).boundingBox(), c = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), ids[0]);
  const at = (x, y) => [box.x + box.width / 2 + (x - c.x) * c.zoom, box.y + box.height / 2 + (y - c.y) * c.zoom];
  const shot = async () => { await sleep(700); return (await p.locator(`[data-panel-id="${ids[0]}"]`).screenshot()).toString('base64'); };
  const facet = (id, f) => p.evaluate(async ([id, f]) => JSON.parse(await __iron.save()).facets[f][id], [id, f]);
  const value = async (id) => JSON.stringify((await facet(id, 'let')).value);
  return { p, at, shot, show, value };
}

/** A walk through the page; the pictures and values on the way. */
async function walk({ p, at, shot, show, value }) {
  const out = {}, move = async (x, y) => { await p.mouse.move(...at(x, y)); await sleep(20); };
  out['at rest'] = await shot();
  await move(364, 232); await p.mouse.down();
  for (let i = 1; i <= 12; i++) await move(364 + i, 232);
  out['in a drag'] = await shot();
  await p.mouse.up();
  out['let go'] = await shot(); out['R1 let go'] = await value('#7Q');
  await p.keyboard.press('Meta+z');
  out['undone'] = await shot(); out['R1 undone'] = await value('#7Q');
  // The detector is dragged natively: the engine writes the input itself.
  await move(1286, 360); await p.mouse.down(); for (let i = 1; i <= 10; i++) await move(1286 - 4 * i, 360);
  out['the detector'] = await shot(); await p.mouse.up();
  out['back let go'] = await value('#7X');
  // Another page is shown, and an input moved from there.
  await show(1);
  await p.evaluate(() => __iron.edit('<edit><set id="#7Q" value="70"/></edit>'));
  await show(0);
  out['shown again'] = await shot();
  await move(1403, 910); await p.mouse.down(); await p.mouse.up();
  out['the button'] = await shot(); out['R1 after the button'] = await value('#7Q');
  await move(20, 20);
  return out;
}

const [old, live] = await Promise.all([open(false), open(true)]);
const a = await walk(old), l = await walk(live);
for (const k in a) say(a[k] === l[k], `${k}: ${/^(R1|back)/.test(k) ? `${a[k]} and ${l[k]}` : 'the same picture'}`);
say(new Set(['at rest', 'in a drag', 'the detector', 'shown again'].map((k) => a[k])).size === 4, 'and the pictures differ from one another');

// One of the six never ends when R1 passes 60. It is stopped, the others go on, and it comes back.
const { p, at, shot } = live;
await p.mouse.click(...at(700, 20));
await p.evaluate(async () => __iron.load(await __iron.save()));
const before = await shot();
await p.evaluate(async () => {
  const d = JSON.parse(await __iron.save()), q = d.facets.query['#84'], was = 'const s = [], [x, y, w, h]';
  if (!q.source.includes(was)) throw new Error('#84 begins otherwise');
  q.source = q.source.replace(was, "const spin = ui.derived(() => { while (rx().efl > 105); return ''; });\n  const s = [ui.text({ key: 'spin', x: 800, y: 500, content: spin })], [x, y, w, h]");
  await __iron.load(JSON.stringify(d));
});
const looped = await shot();
say(looped === before, 'a model with a loop in it draws as long as the loop ends');
await p.evaluate(() => __iron.edit('<edit><set id="#7Q" value="90"/></edit>')); await sleep(1200);
const stuck = await shot();
await p.evaluate(() => __iron.edit('<edit><set id="#7Q" value="50.3"/></edit>')); await sleep(800);
const back = await shot();
say(stuck !== before, 'one that never ends is stopped, and the rest go on');
say(back === before && (await p.evaluate(() => __iron.command({ op: 'frame_stats' }))).settled, 'and it comes back');
if (process.env.SHOTS) for (const [k, v] of Object.entries({ before, looped, stuck, back })) writeFileSync(`${process.env.SHOTS}/live-${k}.png`, Buffer.from(v, 'base64'));
console.log(problems.length ? `FAIL live models\n${problems.join('\n')}` : `PASS live models at ${DPR}x`);
await b.close();
process.exit(problems.length ? 1 : 0);
