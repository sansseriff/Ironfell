// The demo's seven pages: after every stroke, undo, native drag, button and edit from another page, what is on the screen is what a
// second window shows that has just loaded the same document. Then the Ising page's clock, and a model that never ends. BASE, DPR.
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.BASE || 'http://localhost:5185/Ironfell/', DPR = +(process.env.DPR || 1);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// A page, and a drag on it.
const PAGES = [['heatsink', [1197, 236], [1330, 236]], ['cantilever beam', [1405, 360], [1250, 360]], ['low-pass filter', [568, 150], [650, 150]], ['solar + battery', [648, 402], [648, 340]], ['cryogenic coax', [1240, 347], [1300, 347]]];
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [], pictures = {};
const say = (ok, what) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`); if (!ok) problems.push(what); };

async function open() {
  const p = await b.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: DPR });
  p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
  p.on('console', (m) => { if (/panicked/.test(m.text())) problems.push(m.text().slice(0, 300)); });
  await p.goto(BASE + '?demo&layout=default');
  await p.waitForFunction(() => globalThis.__documentOpened && globalThis.__dock, null, { timeout: 12_000 });
  await sleep(800);
  await p.evaluate(() => __dock.getPanel('tour')?.api.close());
  // What is over the canvas is the browser's to draw, and not always alike to the last shade.
  await p.addStyleTag({ content: '.html-part { visibility: hidden }' });
  const names = ['achromatic doublet', ...PAGES.map((x) => x[0]), 'ising model'];
  const ids = await p.evaluate(async (names) => {
    // The coax's pulses go by a clock of the document's: held still.
    const r = await __iron.edit('<edit><set id="#9S" args.playing="false"/></edit>'); if (!r.ok) throw Error(JSON.stringify(r));
    const d = JSON.parse(await __iron.save());
    const page = (name) => Object.keys(d.nodes).find((k) => d.nodes[k].ty === 'composition' && d.facets.name[k]?.text === name);
    return names.map((n) => __dock.panels.find((p) => p.params?.spec?.source === page(n)).id);
  }, names);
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

/** The same but for the last digit of a number: a few pixels of an edge, some shades apart. */
const alike = (p, a, b) => a === b || p.evaluate(async (two) => {
  const [x, y] = await Promise.all(two.map(async (s) => {
    const i = await createImageBitmap(await (await fetch(`data:image/png;base64,${s}`)).blob()), c = new OffscreenCanvas(i.width, i.height).getContext('2d');
    c.drawImage(i, 0, 0);
    return c.getImageData(0, 0, i.width, i.height).data;
  }));
  let n = 0;
  for (let i = 0; i < x.length; i++) if (x[i] !== y[i] && (Math.abs(x[i] - y[i]) > 8 || ++n > 20)) return false;
  return x.length === y.length;
}, [a, b]);
/** What `at` and `shot` show now, with nothing selected, beside a window that has just loaded the document. */
const beside = (p, fresh) => async (what, name, { at, shot }, empty = [700, 20]) => {
  await p.mouse.click(...at(...empty)); await p.mouse.move(...at(8, 8));
  const here = await shot();
  const doc = await p.evaluate(() => __iron.save());
  await fresh.p.evaluate((d) => __iron.load(d), doc); await sleep(300);
  const there = await (await fresh.page(name)).shot();
  say(await alike(p, here, there), `${what}: as a fresh window shows it`);
  if (here !== there) Object.assign(pictures, { [`${what} here`]: here, [`${what} fresh`]: there });
  return here;
};

const [live, live2, live3, fresh, fresh2] = await Promise.all([open(), open(), open(), open(), open()]);
// Three walks at once, each in windows of its own.
await Promise.all([doublet(live, beside(live.p, fresh)), others(live2, beside(live2.p, fresh2)), simulation(live3)]);
await endless(live);

async function doublet(live, same) {
const { p, at, shot, show, value } = live;
const move = async (x, y) => { await p.mouse.move(...at(x, y)); await sleep(20); };

const D = 'achromatic doublet', R1 = await value('#7Q');
const rest = await same('at rest', D, live);
await move(364, 232); await p.mouse.down();
for (let i = 1; i <= 12; i++) await move(364 + i, 232);
say((await shot()) !== rest && (await value('#7Q')) === R1, 'a stroke shows before it is let go, and writes nothing yet');
await p.mouse.up();
const bent = await same('let go', D, live), to = await value('#7Q');
say(bent !== rest && to !== R1, `and then it is written: ${R1} to ${to}`);
await p.keyboard.press('Meta+z');
say((await same('undone', D, live)) === rest && (await value('#7Q')) === R1, 'undone, it is as it was');
// The detector is dragged natively: the engine writes the input itself.
await move(1286, 360); await p.mouse.down(); for (let i = 1; i <= 10; i++) await move(1286 - 4 * i, 360); await p.mouse.up();
say((await same('the detector', D, live)) !== rest, 'a native drag moves it');
// Another page is shown, and an input moved from there.
await show(1);
await p.evaluate(() => __iron.edit('<edit><set id="#7Q" value="70"/></edit>'));
await show(0);
await same('shown again', D, live);
await move(1403, 910); await p.mouse.down(); await p.mouse.up();
// Its action is the model's: what it sets comes with the answer.
for (let i = 0; i < 40 && (await value('#7Q')) !== R1; i++) await sleep(50);
say((await value('#7Q')) === R1, 'a button sets it back');
await same('the button', D, live);

}

/** Every other page: a drag there and back and there again, let go, and undone. */
async function others({ p, page }, same) {
for (const [name, from, to] of PAGES) {
  const here = await page(name), { at, shot } = here, steps = 40, was = await shot();
  await p.mouse.move(...at(...from)); await p.mouse.down();
  for (let i = 1; i <= steps; i++) {
    const u = (1 - Math.cos((i / steps) * 3 * Math.PI)) / 2;
    await p.mouse.move(...at(from[0] + (to[0] - from[0]) * u, from[1] + (to[1] - from[1]) * u)); await sleep(12);
  }
  await p.mouse.up();
  const moved = await same(`${name}, let go`, name, here);
  await p.keyboard.press('Meta+z');
  const back = await same(`${name}, undone`, name, here);
  say(moved !== back && (await alike(p, back, was)), `${name}: the drag did something, and undo took it back`);
}

}

/** The simulation's own clock: it runs, stands still when paused or hidden, and its buttons and brush work. */
async function simulation({ p, page, show }) {
  const { at, shot } = await page('ising model');
  const press = async (x, y) => { await p.mouse.click(...at(x, y)); await p.mouse.move(...at(8, 8)); };
  const running = await shot();
  say(running !== (await shot()), 'the simulation runs by itself');
  await press(861, 292);
  const paused = await shot();
  say(paused === (await shot()), 'and pauses');
  await show(0); await show(6);
  const again = await shot();
  say(await alike(p, paused, again), 'paused, it is the same after another page was shown');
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
  say(await alike(p, back, up), 'and painting the other way takes that back');
  if (back !== up) Object.assign(pictures, { up, painted, back });
  await press(861, 292);
  say((await shot()) !== painted, 'it goes on');
  await show(0);
  const asks = async () => (await p.evaluate(() => __iron.command({ op: 'frame_stats' }))).work.asks, before = await asks();
  await sleep(700);
  say((await asks()) === before, 'hidden, it is given no time');
}

/** One of the six never ends when R1 passes 60. It is stopped, the others go on, and it comes back. */
async function endless({ p, at, shot }) {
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
Object.assign(pictures, { before, looped, stuck, 'back again': back });
}
if (process.env.SHOTS) for (const [k, v] of Object.entries(pictures)) writeFileSync(`${process.env.SHOTS}/live-${k.replace(/\W+/g, '-')}.png`, Buffer.from(v, 'base64'));
console.log(problems.length ? `FAIL live models\n${problems.join('\n')}` : `PASS live models at ${DPR}x`);
await b.close();
process.exit(problems.length ? 1 : 0);
