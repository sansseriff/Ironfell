// The pair, measured: the same programs in Iron and on a plain page, the same handle dragged by the same mouse. What macOS counts
// for all of Chrome's processes: instructions (work, whatever the clock does), cycles and processor time, a frame. Nothing is
// taken off for a still page, which is shown beside. Chrome goes on compiling the engine in the background for a while after it
// starts: the page is warmed up first, and what its helper threads still do is told apart. --threads says it by thread.
// A page that plays by itself is counted by the sixtieth of a second: Iron draws nothing when nothing changed, and that is no dearer frame.
// macOS. Needs Vite (BASE). Run alone: bun run.mjs [pages] [--rounds 2] [--shots DIR] [--threads].
// --look DIR only takes both pictures of each page.
import { dlopen, ptr } from 'bun:ffi';
import { createRequire } from 'node:module'; import { PAGES, PLAYS, PROGRAMS, VIEW } from './programs.js';
const root = new URL('../../', import.meta.url).pathname, { chromium } = createRequire(root + '.claude/skills/run-iron/')('playwright-core'), BASE = process.env.BASE ?? 'http://localhost:5185/Ironfell/', args = process.argv.slice(2), flag = (n, d) => (args.includes(n) ? args[args.indexOf(n) + 1] : d), rounds = +flag('--rounds', 1), shots = flag('--shots'), looks = flag('--look'), pages = args.filter((x) => x in PAGES), sleep = (t) => new Promise((r) => setTimeout(r, t)), MS = 3000, WARM = +flag('--warm', 12000);
const built = await Bun.build({ entrypoints: [root + 'benchmarks/pair/plain.ts'], minify: true }); if (!built.success) throw new AggregateError(built.logs); const script = await built.outputs[0].text();
const least = await Bun.build({ entrypoints: [root + 'benchmarks/pair/straight.ts'], minify: true }); if (!least.success) throw new AggregateError(least.logs); const straight = await least.outputs[0].text();
const { proc_pid_rusage, proc_pidinfo } = dlopen('/usr/lib/libproc.dylib', { proc_pid_rusage: { args: ['i32', 'i32', 'ptr'], returns: 'i32' }, proc_pidinfo: { args: ['i32', 'i32', 'u64', 'ptr', 'i32'], returns: 'i32' } }).symbols;
/** Instructions, cycles and processor ms of every process of Chrome so far, by kind. rusage_info_v4: a 16-byte id, then 64-bit numbers; times in 24 MHz ticks. */
async function used(b) { const c = await b.newBrowserCDPSession(), { processInfo } = await c.send('SystemInfo.getProcessInfo'), out = {}; await c.detach(); for (const { type, id } of processInfo) { const u = new BigUint64Array(40); if (proc_pid_rusage(id, 4, ptr(u)) !== 0) continue; const o = (out[/GPU/i.test(type) ? 'graphics' : type === 'renderer' ? 'page' : 'browser'] ??= [0, 0, 0]); o[0] += Number(u[2 + 29]) / 1e6; o[1] += Number(u[2 + 30]) / 1e6; o[2] += Number(u[2] + u[3]) / 24000; } return out; }
/** Million instructions by thread of every process so far: PROC_PIDLISTTHREADIDS, then for each its name (THREADID64INFO) and THREADCOUNTS, which has five numbers for each kind of core. */
async function threads(b) { const c = await b.newBrowserCDPSession(), { processInfo } = await c.send('SystemInfo.getProcessInfo'), out = {}; await c.detach();
  for (const { type, id } of processInfo) { const ids = new BigUint64Array(400), n = proc_pidinfo(id, 28, 0n, ptr(ids), 3200) / 8;
    for (let i = 0; i < n; i++) { const u = new BigUint64Array(40), name = new Uint8Array(112); if (proc_pidinfo(id, 34, ids[i], ptr(u), 320) <= 0) continue; proc_pidinfo(id, 15, ids[i], ptr(name), 112); let sum = 0; for (let k = 0; k < new Uint16Array(u.buffer)[0]; k++) sum += Number(u[1 + k * 5]) / 1e6; const at = `${/GPU/i.test(type) ? 'graphics' : type === 'renderer' ? 'page' : 'browser'} ${new TextDecoder().decode(name.slice(48)).replace(/\0.*$/s, '').replace(/\d+$/, '') || '(no name)'}`; out[at] = (out[at] ?? 0) + sum; } } return out; }
const HELPERS = 'page ThreadPoolForegroundWorker';
/** The mouse, back and forth along the handle's track: a tenth to nine tenths. */
const stroke = async (p, [x, y], zoom, ms, held) => { for (const t0 = performance.now(); performance.now() - t0 < ms;) { const u = held ? 0 : (1 - Math.cos((performance.now() - t0) / 1000 * Math.PI * 1.5)) / 2; await p.mouse.move(x + 600 * zoom * u, y + (held ? 0 : 1)); await sleep(6); } };
async function iron(b, page) {
  const p = await b.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2 }); await p.goto(BASE + '?new=empty'); await p.waitForFunction(() => globalThis.__documentOpened !== undefined && globalThis.__iron?.code); await sleep(500);
  const made = await p.evaluate(([progs, V, uses]) => __iron.code.run(`const V = ${JSON.stringify(V)}, S = ${JSON.stringify(progs)}, page = (await iron.index()).compositions.find(c => c.dims === '2d'), tx = await iron.tx(), a = tx.createParam(page.id, 'a', V.start); let solid;
    const made = {};
    for (const { use, inputs, reads, in: where } of ${JSON.stringify(uses)}) {
      if (where === 'solid' && !solid) { solid = tx.createComposition('Solid', '3d'); tx.set(solid, { ground: 'shadow' }); const cam = tx.camera(solid, { name: 'cam', position: V.eye, rotation: iron.lookAt(V.eye, V.at), fov: V.fov, aspect: V.width / V.height }); tx.embed(page.id, solid, { x: V.x, y: V.y, width: V.width, height: V.height, camera: cam }); }
      const given = Object.entries(inputs ?? {}).map(([k, v]) => [k, tx.createParam(page.id, k, v)]), read = Object.entries(reads ?? {}).map(([k, [of, name]]) => [k, made[of].out(name)]);
      made[use] = tx.createCodeModel(where === 'solid' ? solid : page.id, { name: use, inputs: { ...(read.some(([k]) => k === 'a') ? {} : { a }), ...Object.fromEntries([...given, ...read]) }, source: S[use] });
    }
    const r = await tx.commit('pair'); return r.errors?.length ? r.errors : r.codeModels?.find(m => m.error)?.error ?? { page: page.id };`), [PROGRAMS, VIEW, PAGES[page]]); if (!made.returned?.page) throw new Error(JSON.stringify(made).slice(0, 600));
  await sleep(500);
  // Only the page: the editor's own panels would cover some of it.
  await p.evaluate(() => { for (const q of [...__dock.panels]) if (q.id !== 'viewer') q.api.close(); }); await sleep(700); const id = 'viewer', box = await p.evaluate(() => { const r = document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }), c = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), id), left = box[0] + box[2] / 2 - c.x * c.zoom, top = box[1] + box[3] / 2 - c.y * c.zoom;
  return { p, zoom: c.zoom, left, top, handle: [left + (100 + 900 * VIEW.start) * c.zoom, top + 440 * c.zoom], frames: async () => (await p.evaluate(() => __iron.command({ op: 'frame_stats' }))).work.presents, clip: { x: left, y: top, width: 1160 * c.zoom, height: 800 * c.zoom } };
}
async function plain(b, page, like) { const p = await b.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2 }); p.on('pageerror', (e) => console.log('ERR', e.message)); await p.setContent('<!doctype html><body style="margin:0;background:#fff;user-select:none">'); await p.addScriptTag({ content: script, type: 'module' }); await p.waitForFunction(() => globalThis.start); await p.evaluate(([n, z, l, t]) => start(n, z, l, t), [page, like.zoom, like.left, like.top]); await sleep(300); return { ...like, p, frames: () => p.evaluate(() => pair.frames()) }; }
/** The least it can cost: `straight.ts`, on one thread or on three. Shared memory needs a page of its own origin with these headers. */
const floor = (three) => async (b, page, like) => { const p = await b.newPage({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2 }); p.on('pageerror', (e) => console.log('ERR', e.message)); p.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') console.log('ERR', m.text().slice(0, 300)); }); await p.route('http://localhost:5999/', (r) => r.fulfill({ contentType: 'text/html', headers: { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' }, body: '<!doctype html><body style="margin:0;background:#fff;user-select:none">' })); await p.goto('http://localhost:5999/'); await p.addScriptTag({ content: straight, type: 'module' }); await p.waitForFunction(() => globalThis.start); await p.evaluate(([v, t, s]) => start(v, t, s), [{ page, zoom: like.zoom, left: like.left, top: like.top, width: 1600, height: 1000, dpr: 2 }, three, straight]); await sleep(300); return { ...like, p, frames: () => p.evaluate(() => pair.frames()) }; };
const all = pages.length ? pages : Object.keys(PAGES), sides = (page) => [['Iron', iron], ['plain', plain], ...(args.includes('--floor') && ['still', 'bars', 'group', 'flat'].includes(page) ? [['least, 1 thread', floor(false)], ['least, 3 threads', floor(true)]] : [])];
const launch = () => chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] }), sum = (of) => Object.values(of).reduce((a, b) => a + b, 0);
/** Look at both and measure nothing: what they show at the start and a while later. */
if (looks) { const waits = [...all]; await Promise.all([0, 1, 2].map(async () => { for (let page; (page = waits.shift());) { let like; for (const [what, open] of sides(page)) { const b = await launch(), v = await open(b, page, like); like ??= v; const { p, handle, zoom } = v; if (!PLAYS.includes(page)) { await p.mouse.move(...handle); await p.mouse.down(); for (let i = 0; i <= 10; i++) { await p.mouse.move(handle[0] + 36 * zoom * i, handle[1]); await sleep(30); } } await sleep(900); await p.screenshot({ path: `${looks}/${page}-${what}.png`, clip: v.clip }); await b.close(); } } })); process.exit(0); }
/** One side of a page: its frames, and million instructions a frame by process and by thread, with what a page that rests costs a sixtieth of a second. */
async function measure(page, what, open, like) {
  const b = await launch(), v = await open(b, page, like), { p, handle, zoom } = v, plays = PLAYS.includes(page), go = (ms) => (plays ? sleep(ms) : stroke(p, handle, zoom, ms));
  if (shots) await p.screenshot({ path: `${shots}/${page}-${what}.png`, clip: v.clip });
  if (!plays) { await p.mouse.move(...handle); await p.mouse.down(); }
  await go(open === iron ? WARM : 3000); await sleep(500); const s0 = await used(b); await sleep(1000); const s1 = await used(b), t1 = await threads(b), n = await v.frames(); await go(MS); const drew = (await v.frames()) - n, k = plays ? MS * 0.06 : drew, s2 = await used(b), t2 = await threads(b), per = (x, y, i, d) => Object.fromEntries(Object.keys(s2).map((q) => [q, (y[q][i] - (x[q]?.[i] ?? 0)) / d]));
  if (shots) await p.screenshot({ path: `${shots}/${page}-${what}-moved.png`, clip: v.clip });
  await b.close();
  return { like: v, k: drew, by: per(s1, s2, 0, k), cycles: sum(per(s1, s2, 1, k)), ms: sum(per(s1, s2, 2, k)), still: plays ? null : sum(per(s0, s1, 0, 60)), threads: Object.fromEntries(Object.keys(t2).map((q) => [q, ((t2[q] ?? 0) - (t1[q] ?? 0)) / k])) };
}
const ratios = [];
for (const page of all) for (let r = 0; r < rounds; r++) { const got = {}; let like;
  for (const [what, open] of sides(page)) { const m = (got[what] = await measure(page, what, open, like)); like ??= m.like;
    if (args.includes('--threads')) for (const [q, v] of Object.entries(m.threads).sort((a, z) => z[1] - a[1])) if (v > 0.05) console.log(v.toFixed(2).padStart(12), what, q); }
  const say = (m) => `${sum(m.by).toFixed(1).padStart(6)} (${Object.entries(m.by).map(([q, v]) => `${q} ${v.toFixed(1)}`).join(' ')}) ${m.ms.toFixed(1)} ms${m.still === null ? '' : `, still ${m.still.toFixed(1)}`}, ${m.k} frames`, ratio = sum(got.Iron.by) / sum(got.plain.by); ratios.push(ratio);
  console.log(`${page.padEnd(10)}${ratio.toFixed(2)}  ${Object.entries(got).map(([what, m]) => `${what} ${say(m)}`).join('  |  ')}`); }
if (ratios.length > 1) console.log(`${'mean'.padEnd(10)}${Math.exp(ratios.reduce((a, r) => a + Math.log(r), 0) / ratios.length).toFixed(2)}  Iron's instructions a frame over the plain page's, geometric`);
