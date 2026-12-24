// Six demo pages with their models as they are, then as live ones (tests/fixtures/live): the same pictures at rest,
// in a drag and after an undo; a button; a hidden page; a model that never ends; the Ising page's clock. BASE, DPR.
import { createRequire } from 'node:module';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.BASE || 'http://localhost:5185/Ironfell/', DPR = +(process.env.DPR || 1);
const root = new URL('../../../', import.meta.url).pathname, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// All but the coax page's one.
const MODELS = readdirSync(`${root}tests/fixtures/live`).filter((f) => f.endsWith('.js') && f !== '96.js').map((f) => f.slice(0, -3));
// A page, and a drag on it.
const PAGES = [['heatsink', [1197, 236], [1330, 236]], ['cantilever beam', [1405, 360], [1250, 360]], ['low-pass filter', [568, 150], [650, 150]], ['solar + battery', [648, 402], [648, 340]]];
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [], pictures = {};
const say = (ok, what) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`); if (!ok) problems.push(what); };

async function open(live) {
  const p = await b.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: DPR });
  p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
  p.on('console', (m) => { if (/panicked/.test(m.text())) problems.push(m.text().slice(0, 300)); });
  await p.goto(BASE + '?demo&layout=default');
  await p.waitForFunction(() => globalThis.__documentOpened && globalThis.__dock);
  await sleep(800);
  await p.evaluate(() => __dock.getPanel('tour')?.api.close());
  const src = Object.fromEntries((live ? MODELS : []).map((i) => ['#' + i, readFileSync(`${root}tests/fixtures/live/${i}.js`, 'utf8')]));
  const names = ['achromatic doublet', ...PAGES.map((x) => x[0]), 'ising model'];
  const ids = await p.evaluate(async ([src, names]) => {
    const d = JSON.parse(await __iron.save());
    for (const n in src) Object.assign(d.facets.query[n], { model: 'code:live', source: src[n] });
    // The simulation has a clock of its own.
    if (src['#6I']) { const q = d.facets.query['#6I'].input; q.bind = q.bind.replace(/t: #\S+?\.port\.signal, /, ''); }
    await __iron.load(JSON.stringify(d));
    const page = (name) => Object.keys(d.nodes).find((k) => d.nodes[k].ty === 'composition' && d.facets.name[k]?.text === name);
    return names.map((n) => __dock.panels.find((p) => p.params?.spec?.source === page(n)).id);
  }, [src, names]);
  const show = async (i) => { await p.evaluate((i) => __dock.getPanel(i).api.setActive(), ids[i]); await sleep(900); };
  await sleep(1200);
  await show(0);
  const box = await p.locator(`[data-panel-id="${ids[0]}"]`).boundingBox(), c = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), ids[0]);
  const at = (x, y) => [box.x + box.width / 2 + (x - c.x) * c.zoom, box.y + box.height / 2 + (y - c.y) * c.zoom];
  const shot = async () => { await sleep(700); return (await p.locator(`[data-panel-id="${ids[0]}"]`).screenshot()).toString('base64'); };
  const facet = (id, f) => p.evaluate(async ([id, f]) => JSON.parse(await __iron.save()).facets[f][id], [id, f]);
  const value = async (id) => JSON.stringify((await facet(id, 'let')).value);
  /** Another page: where its points are, and its picture. */
  const page = async (name) => {
    const id = ids[names.indexOf(name)], panel = p.locator(`[data-panel-id="${id}"]`);
    await show(names.indexOf(name));
    const box = await panel.boundingBox(), c = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), id);
    const at = (x, y) => [box.x + box.width / 2 + (x - c.x) * c.zoom, box.y + box.height / 2 + (y - c.y) * c.zoom];
    const shot = async (o) => { await sleep(500); return (await panel.screenshot(o)).toString('base64'); };
    return { at, shot };
  };
  return { p, at, shot, show, value, page };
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

/** Every other page: a drag there and back and there again, let go, and undone. */
async function others({ p, page }) {
  const out = {};
  for (const [name, from, to] of PAGES) {
    const { at, shot } = await page(name), steps = 40;
    await p.mouse.move(...at(...from)); await p.mouse.down();
    for (let i = 1; i <= steps; i++) {
      const u = (1 - Math.cos((i / steps) * 3 * Math.PI)) / 2;
      await p.mouse.move(...at(from[0] + (to[0] - from[0]) * u, from[1] + (to[1] - from[1]) * u)); await sleep(12);
    }
    out[`${name}, in a drag`] = await shot();
    await p.mouse.up(); await p.mouse.move(...at(8, 8));
    out[`${name}, let go`] = await shot();
    await p.keyboard.press('Meta+z');
    out[`${name}, undone`] = await shot();
  }
  return out;
}

const [old, live] = await Promise.all([open(false), open(true)]);
const a = await walk(old), l = await walk(live);
for (const k in a) say(a[k] === l[k], `${k}: ${/^(R1|back)/.test(k) ? `${a[k]} and ${l[k]}` : 'the same picture'}`);
say(new Set(['at rest', 'in a drag', 'the detector', 'shown again'].map((k) => a[k])).size === 4, 'and the pictures differ from one another');

/** The same but for the last digit of a number: a few pixels of an edge, some shades apart. */
const alike = (a, b) => a === b || live.p.evaluate(async (two) => {
  const [x, y] = await Promise.all(two.map(async (s) => {
    const i = await createImageBitmap(await (await fetch(`data:image/png;base64,${s}`)).blob()), c = new OffscreenCanvas(i.width, i.height).getContext('2d');
    c.drawImage(i, 0, 0);
    return c.getImageData(0, 0, i.width, i.height).data;
  }));
  let n = 0;
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i] && (Math.abs(x[i] - y[i]) > 8 || ++n > 20)) return false;
  return x.length === y.length;
}, [a, b]);
const [c, m] = await Promise.all([others(old), others(live)]);
for (const k in c) { say(await alike(c[k], m[k]), `${k}: the same picture`); if (c[k] !== m[k]) Object.assign(pictures, { [`${k} old`]: c[k], [`${k} live`]: m[k] }); }
for (const [name] of PAGES) say(m[`${name}, let go`] !== m[`${name}, undone`], `${name}: and the drag did something`);

// The simulation's own clock: it runs, stands still when paused or hidden, and its buttons and brush work.
{
  const { p, page, show } = live, { at, shot } = await page('ising model');
  const press = async (x, y) => { await p.mouse.click(...at(x, y)); await p.mouse.move(...at(8, 8)); };
  const running = await shot();
  say(running !== (await shot()), 'the simulation runs by itself');
  await press(861, 292);
  const paused = await shot();
  say(paused === (await shot()), 'and pauses');
  await show(0); await show(5);
  const again = await shot();
  say(await alike(paused, again), 'paused, it is the same after another page was shown');
  if (paused !== again) Object.assign(pictures, { paused, again });
  await press(1348, 292);
  const up = await shot();
  say(up !== paused, 'a button sets every spin up while it is paused');
  const stroke = async () => { await p.mouse.move(...at(200, 400)); await p.mouse.down(); for (let i = 0; i < 12; i++) await p.mouse.move(...at(200 + 20 * i, 400 + 10 * i)); await p.mouse.up(); await p.mouse.move(...at(8, 8)); };
  await p.keyboard.down('Shift'); await stroke(); await p.keyboard.up('Shift');
  const painted = await shot();
  say(painted !== up, 'a stroke paints on it');
  await stroke();
  await press(700, 20); // nothing selected
  const back = await shot();
  say(await alike(back, up), 'and painting the other way takes that back');
  if (back !== up) Object.assign(pictures, { up, painted, back });
  await press(861, 292);
  say((await shot()) !== painted, 'it goes on');
  await show(0);
  const asks = async () => (await p.evaluate(() => __iron.command({ op: 'frame_stats' }))).work.asks, before = await asks();
  await sleep(700);
  say((await asks()) === before, 'hidden, it is given no time');
}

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
if (process.env.SHOTS) for (const [k, v] of Object.entries({ before, looped, stuck, 'back again': back, ...pictures })) writeFileSync(`${process.env.SHOTS}/live-${k.replace(/\W+/g, '-')}.png`, Buffer.from(v, 'base64'));
console.log(problems.length ? `FAIL live models\n${problems.join('\n')}` : `PASS live models at ${DPR}x`);
await b.close();
process.exit(problems.length ? 1 : 0);
