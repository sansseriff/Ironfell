// Does anything grow that should not? Each scene does one everyday thing over and over, coming back to where it
// began, and after every round this counts what is still held: the engine's own memory, JavaScript's after a
// clean-up, each kind of GPU object, the page's elements. What goes on rising is a leak.
//   TRACE=1: of one scene, what the first five of nine rounds made and is still held, by where they were asked for.
//   SCENES=tabs,panels (all)  ROUNDS=9  WASM=<a build made to count, `--features count-heap`>  JOBS=7  BASE  OUT=<json>
import { createRequire } from 'node:module';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.BASE || 'http://localhost:5185/Ironfell/', ROUNDS = +(process.env.ROUNDS || 9), WARM = 3;
const root = new URL('../../../', import.meta.url).pathname, sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** In the engine's worker, before it starts: know its memory, and every GPU object until it is destroyed or collected. */
function watch() {
  const live = new Map(), at = { made: 0, peak: 0, bytes: 0 };
  let next = 0, made = {}, heard = false;
  const errors = [];
  const gone = new FinalizationRegistry((id) => drop(id));
  const drop = (id) => { const o = live.get(id); if (o) { at.bytes -= o.bytes; live.delete(id); } };
  const ids = new WeakMap(), note = (o, kind, label, bytes = 0) => {
    const id = ++next;
    ids.set(o, id); live.set(id, { kind, label: label || '-', bytes }); gone.register(o, id);
    at.made++; at.bytes += bytes; if (bytes) { const m = made[`${kind}: ${label || '-'}`] ??= [0, 0]; m[0]++; m[1] += bytes; } at.peak = Math.max(at.peak, at.bytes);
    return o;
  };
  const wrap = (type, name, kind, bytes = () => 0) => {
    const make = type.prototype[name];
    type.prototype[name] = function (d) {
      if (!heard && this instanceof GPUDevice) { heard = true; this.addEventListener('uncapturederror', (e) => errors.push(e.error.message.slice(0, 300))); }
      return note(make.apply(this, arguments), kind, d?.label, bytes(d, this));
    };
  };
  const texel = { r8unorm: 1, rg8unorm: 2, rgba16float: 8, 'depth24plus-stencil8': 4, depth32float: 4, rgba32float: 16, r32float: 4 };
  wrap(GPUDevice, 'createBuffer', 'buffer', (d) => d.size);
  wrap(GPUDevice, 'createTexture', 'texture', (d) => {
    const s = d.size, [w, h = 1, n = 1] = Symbol.iterator in s ? [...s] : [s.width, s.height, s.depthOrArrayLayers];
    return w * h * n * (d.sampleCount ?? 1) * (texel[d.format] ?? 4) * (d.mipLevelCount > 1 ? 4 / 3 : 1);
  });
  for (const [name, kind] of [['createBindGroup', 'bind group'], ['createBindGroupLayout', 'layout'], ['createSampler', 'sampler'], ['createShaderModule', 'shader'], ['createRenderPipeline', 'pipeline'], ['createComputePipeline', 'pipeline']]) wrap(GPUDevice, name, kind);
  wrap(GPURenderBundleEncoder, 'finish', 'bundle');
  wrap(GPUTexture, 'createView', 'view');
  for (const type of [GPUBuffer, GPUTexture]) { const f = type.prototype.destroy; type.prototype.destroy = function () { drop(ids.get(this)); return f.call(this); }; }
  let wasm;
  // Where each block told of was asked for, by address (a build made to count).
  const asked = new Map();
  let round = 0;
  Error.stackTraceLimit = 60;
  globalThis.__asked = (at, size) => { asked.set(at, [size, new Error().stack, round]); };
  globalThis.__freed = (at) => { asked.delete(at); };
  globalThis.__trace = (oneIn, n) => { if (!n) asked.clear(); round = n; wasm.heap_trace(oneIn); };
  globalThis.__kept = (oneIn) => {
    const by = new Map();
    for (const [size, stack, when] of asked.values()) {
      // What the last rounds made may be what is in use now.
      if (when > 4) continue;
      const names = stack.split('\n').slice(2).map((l) => l.match(/at (.+?) \(wasm|at (.+?) \(/)).map((m) => (m?.[1] ?? m?.[2] ?? '?').replace(/^ironfell\S*?\.wasm\./, '').replace(/\[[0-9a-f]{16}\]/g, '')).filter((f) => !/__rust|^\?$|alloc::|raw_vec|RawVec|hashbrown|GlobalAlloc|__rg_|finish_grow|spec_from|SpecFrom|core::iter/.test(f));
      const k = names.slice(0, 14).join(' < '), v = by.get(k) ?? [0, 0];
      v[0] += oneIn; v[1] += size * oneIn; by.set(k, v);
    }
    return [...by].sort((a, b) => b[1][1] - a[1][1]).slice(0, 25);
  };
  for (const k of ['instantiate', 'instantiateStreaming']) {
    const f = WebAssembly[k];
    WebAssembly[k] = async function () { const r = await f.apply(this, arguments); const e = (r.instance ?? r).exports; if (e.memory && !wasm) wasm = e; return r; };
  }
  globalThis.__held = () => {
    const out = { 'engine heap size': wasm.memory.buffer.byteLength, 'GPU bytes': at.bytes, 'GPU peak': at.peak, 'GPU made': at.made }, kinds = {};
    at.peak = at.bytes;
    const by = made; made = {};
    if (wasm.heap_bytes) {
      let bytes = 0, blocks = 0;
      for (let i = 0; i < 32; i++) { const b = wasm.heap_bytes(i); bytes += b; blocks += wasm.heap_blocks(i); if (b) kinds[`engine blocks to ${2 ** i} B`] = b; }
      Object.assign(out, { 'engine in use': bytes, 'engine blocks': blocks });
    }
    for (const o of live.values()) kinds[`${o.kind}: ${o.label}`] = (kinds[`${o.kind}: ${o.label}`] ?? 0) + 1;
    return { ...out, 'GPU objects': live.size, kinds, by, errors };
  };
}

const DRAGS = { heatsink: [[1197, 236], [1330, 236]], 'cantilever beam': [[1405, 360], [1250, 360]], 'achromatic doublet': [[364, 232], [380, 232]], 'low-pass filter': [[568, 150], [650, 150]], 'solar + battery': [[648, 402], [648, 340]], 'ising model': [[974, 220], [900, 220]] };
const TURN = { heatsink: [[192, 830], [330, 800]], 'cryogenic coax': [[900, 440], [1020, 415]] };
let word = 0;

// `once` sets a scene up, `round` is done over and over.
const drag = (name, way = DRAGS) => ({
  once: (t) => t.show(name),
  round: async (t) => { await t.stroke(name, ...way[name]); await t.undo(); },
});
const shape = (t, xml) => t.edit(xml).then((r) => r.aliases);
const SCENES = {
  ...Object.fromEntries(Object.keys(DRAGS).map((n) => [`drag ${n}`, drag(n)])),
  ...Object.fromEntries(Object.keys(TURN).map((n) => [`turn ${n}`, drag(n, TURN)])),
  ...Object.fromEntries(['achromatic doublet', 'low-pass filter', 'ising model'].map((n) => [`live ${n}`, { ...drag(n), live: true }])),
  'run ising': { once: (t) => t.show('ising model'), round: () => sleep(3500) },
  'live run ising': { live: true, once: (t) => t.show('ising model'), round: () => sleep(3500) },
  still: { once: (t) => t.show('achromatic doublet'), round: () => sleep(2500) },
  tabs: { round: async (t) => { for (const n of t.names) { await t.show(n); await sleep(250); } } },
  'live tabs': { live: true, round: async (t) => { for (const n of t.names) { await t.show(n); await sleep(250); } } },
  panels: {
    once: (t) => t.show('heatsink'),
    round: async (t) => {
      for (const n of ['cryogenic coax', 'coax 3D', 'low-pass filter']) {
        await t.p.evaluate((source) => __dock.addPanel({ id: 'again', component: 'view', title: 'again', params: { spec: { source, notation: 'composition' } } }).api.setActive(), t.page(n));
        await sleep(600);
        await t.p.evaluate(() => __dock.getPanel('again').api.close());
        await sleep(100);
      }
    },
  },
  zoom: {
    once: (t) => t.show('achromatic doublet'),
    round: async (t) => {
      await t.p.mouse.move(...(await t.at('achromatic doublet', 800, 500)));
      await t.p.keyboard.down('Control');
      for (const by of [-60, 60]) for (let i = 0; i < 25; i++) { await t.p.mouse.wheel(0, by); await sleep(16); }
      await t.p.keyboard.up('Control');
      for (const by of [40, -40]) for (let i = 0; i < 15; i++) { await t.p.mouse.wheel(by, by); await sleep(16); }
      await sleep(400);
    },
  },
  resize: { once: (t) => t.show('heatsink'), round: async (t) => { for (const width of [1400, 1500, 1250, 1680]) { await t.p.setViewportSize({ width, height: width - 680 }); await sleep(400); } } },
  hover: {
    once: (t) => t.show('achromatic doublet'),
    round: async (t) => {
      for (let i = 0; i < 60; i++) { await t.p.mouse.move(...(await t.at('achromatic doublet', 60 + 25 * i, 200 + ((i * 97) % 700)))); await sleep(12); }
      for (const [x, y] of [[364, 232], [900, 400], [1286, 360], [700, 20]]) { await t.p.mouse.click(...(await t.at('achromatic doublet', x, y))); await sleep(80); }
    },
  },
  // Shapes with texts, sizes and colours never seen before, then gone again.
  shapes: {
    keeps: 3, // as below. Texts lately seen are kept too, up to 256 of them
    once: (t) => t.show('low-pass filter'),
    round: async (t) => {
      for (let i = 0; i < 12; i++) {
        const w = ++word, r = await shape(t, `<rect id="$r" in="${t.page('low-pass filter')}" x="${w % 500}" y="80" w="${40 + (w % 91)}" h="30" color="#${(w * 7919 % 0xffffff).toString(16).padStart(6, '0')}"/><text id="$t" in="${t.page('low-pass filter')}" x="300" y="${60 + (w % 300)}" content="number ${w} of many" font.size="${10 + (w % 400) / 10}"/>`);
        await sleep(60);
        await t.edit(`<delete id="${r.$r}"/><delete id="${r.$t}"/>`);
        await sleep(40);
      }
      for (let i = 0; i < 24; i++) await t.undo(0);
    },
  },
  solids: {
    keeps: 3, // what was made and undone stays for peers, half a kilobyte each
    once: (t) => t.show('coax 3D'),
    round: async (t) => {
      for (let i = 0; i < 8; i++) {
        const w = ++word, r = await shape(t, `<mesh id="$m" in="${t.page('coax 3D')}" name="m${w}" asset="${['cube', 'sphere', 'cylinder'][w % 3]}" x="${w % 5}"/>`);
        await sleep(100);
        await t.edit(`<delete id="${r.$m}"/>`);
        await sleep(60);
      }
      for (let i = 0; i < 16; i++) await t.undo(0);
    },
  },
  // Every edit is kept to be undone, so this one rises: by how much is the question.
  commits: { once: (t) => t.show('low-pass filter'), rises: true, round: async (t) => { for (let i = 0; i < 40; i++) { await t.edit(`<set id="#3m" value="${(0.5 + (++word % 997) / 1000).toFixed(4)}"/>`); await sleep(20); } } },
  play: {
    once: async (t) => {
      await t.show('low-pass filter');
      const a = await shape(t, `<rect id="$r" in="${t.page('low-pass filter')}" x="100" y="80" w="60" h="30" color="#336699"/><clip in="${t.page('low-pass filter')}" id="$c" start="0" prop="transform2d.x"><key t="0" value="100"/><key t="2" value="900"/></clip><link from="$c" to="$r" rel="animates"/>`);
      if (!a?.$c) throw new Error('no clip');
    },
    round: async (t) => { for (const playing of [true, false]) { await t.p.evaluate((playing) => __iron.command({ op: 'clock_set', fields: JSON.stringify(playing ? { playing, t: 0 } : { playing }) }), playing); await sleep(playing ? 2500 : 100); } },
  },
  load: { round: async (t) => { for (let i = 0; i < 3; i++) { await t.p.evaluate(async () => __iron.load(await __iron.save())); await sleep(700); } } },
  models: {
    once: async (t) => { await t.show('solar + battery'); },
    round: async (t) => { for (let i = 0; i < 4; i++) { await t.p.evaluate(async (w) => { const d = JSON.parse(await __iron.save()), q = d.facets.query['#5b']; q.source = q.source.replace(/\n\/\/ take \d+$/, '') + `\n// take ${w}`; await __iron.load(JSON.stringify(d)); }, ++word); await sleep(700); } },
  },
};
SCENES['live models'] = { ...SCENES.models, live: true };

async function open(b, live) {
  const p = await b.newPage({ viewport: { width: 1680, height: 1000 }, deviceScaleFactor: 2 }), problems = [];
  p.on('pageerror', (e) => problems.push(e.message.slice(0, 200)));
  p.on('console', (m) => { if (/panicked/.test(m.text())) problems.push(m.text().slice(0, 300)); });
  await p.route(/src-ui\/worker\.ts/, async (r) => { const f = await r.fetch(); await r.fulfill({ response: f, body: `(${watch})();\n${await f.text()}` }); });
  if (process.env.WASM) await p.route(/ironfell_bg\.wasm(\?t=\d+)?$/, (r) => r.fulfill({ path: `${process.env.WASM}/ironfell_bg.wasm`, contentType: 'application/wasm' }));
  if (process.env.WASM) await p.route(/ironfell\.js(\?t=\d+)?$/, (r) => r.fulfill({ contentType: 'text/javascript', body: readFileSync(`${process.env.WASM}/ironfell.js`, 'utf8') }));
  const said = [];
  p.on('console', (m) => { if (m.type() === 'error') said.push(m.text().slice(0, 300)); });
  await p.goto(`${BASE}?demo&layout=default`);
  await p.waitForFunction(() => globalThis.__documentOpened && globalThis.__dock, null, { timeout: 12000 }).catch(() => { throw new Error(`it did not open: ${[...problems, ...said].join(' | ')}`); });
  await sleep(1000);
  await p.evaluate(() => __dock.getPanel('tour')?.api.close());
  if (live) {
    const src = Object.fromEntries(readdirSync(`${root}tests/fixtures/live`).filter((f) => f.endsWith('.js') && f !== '96.js').map((f) => ['#' + f.slice(0, -3), readFileSync(`${root}tests/fixtures/live/${f}`, 'utf8')]));
    await p.evaluate(async (src) => {
      const d = JSON.parse(await __iron.save());
      for (const n in src) Object.assign(d.facets.query[n], { model: 'code:live', source: src[n] });
      const q = d.facets.query['#6I'].input; q.bind = q.bind.replace(/t: #\S+?\.port\.signal, /, '');
      await __iron.load(JSON.stringify(d));
    }, src);
    await sleep(1500);
  }
  const doc = JSON.parse(await p.evaluate(() => __iron.save()));
  const page = (name) => Object.keys(doc.nodes).find((k) => doc.nodes[k].ty === 'composition' && doc.facets.name[k]?.text === name);
  const tabs = await p.evaluate(() => Object.fromEntries(__dock.panels.filter((p) => p.params?.spec?.source?.startsWith?.('#')).map((p) => [p.params.spec.source, p.id])));
  const names = Object.keys(tabs).map((s) => doc.facets.name[s]?.text).filter(Boolean);
  const panel = (name) => tabs[page(name)];
  const t = {
    p, page, names, problems,
    async show(name) {
      if (!panel(name)) tabs[page(name)] = await p.evaluate(([source, id]) => { __dock.addPanel({ id, component: 'view', title: id, params: { spec: { source, notation: 'composition' } } }); return id; }, [page(name), `own ${name}`]);
      await p.evaluate((i) => __dock.getPanel(i).api.setActive(), panel(name)); await sleep(500);
    },
    async at(name, x, y) {
      const box = await p.locator(`[data-panel-id="${panel(name)}"]`).boundingBox(), c = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), panel(name));
      return [box.x + box.width / 2 + (x - c.x) * c.zoom, box.y + box.height / 2 + (y - c.y) * c.zoom];
    },
    async stroke(name, from, to) {
      const [a, z] = [await t.at(name, ...from), await t.at(name, ...to)];
      await p.mouse.move(...a); await p.mouse.down();
      for (let i = 1; i <= 110; i++) { const u = (1 - Math.cos((i / 110) * 5 * Math.PI)) / 2; await p.mouse.move(a[0] + (z[0] - a[0]) * u, a[1] + (z[1] - a[1]) * u); await sleep(8); }
      await p.mouse.up(); await sleep(60);
    },
    async undo(ms = 80) { await p.evaluate(() => __iron.undo()); await sleep(ms); },
    async edit(xml) { const r = await p.evaluate((x) => __iron.edit(`<edit>${x}</edit>`), xml); if (!r.ok) throw new Error(JSON.stringify(r).slice(0, 300)); return r; },
  };
  return t;
}

/** Ask every worker and the page for a clean-up, then how much they hold. */
async function reader(t, b) {
  const cdp = await t.p.context().newCDPSession(t.p), targets = [], waits = new Map();
  let n = 0;
  // The model worker is inside the engine's, where the page's own session does not reach.
  const root = await t.p.context().browser().newBrowserCDPSession();
  root.on('Target.receivedMessageFromTarget', (e) => { const m = JSON.parse(e.message); waits.get(m.id)?.(m.result ?? {}); waits.delete(m.id); });
  for (const { targetId, type, url } of (await root.send('Target.getTargets')).targetInfos) {
    if (type === 'worker') targets.push({ s: (await root.send('Target.attachToTarget', { targetId, flatten: false })).sessionId, name: /code_model/.test(url) ? 'model worker' : /src-ui\/worker/.test(url) ? 'engine worker' : url });
  }
  await cdp.send('Performance.enable');
  await sleep(300);
  const to = (s, method, params = {}) => new Promise((r) => { const id = ++n; waits.set(id, r); root.send('Target.sendMessageToTarget', { sessionId: s, message: JSON.stringify({ id, method, params }) }).catch(() => r({})); setTimeout(() => r({}), 5000); });
  let engine;
  for (const w of t.p.workers()) if (await w.evaluate(() => !!globalThis.__held).catch(() => false)) engine = w;
const running = execFileSync('ps', ['-ax', '-o', 'pid=,ppid=,command=']).toString().split('\n').map((l) => l.trim().match(/^(\d+) +(\d+) (.*)/)).filter(Boolean);
  const own = running.find((m) => m[3].includes(b.profile) && !/--type=/.test(m[3]))?.[1], gpu = running.find((m) => m[2] === own && /type=gpu-process/.test(m[3]))?.[1];
  // What each script made since `on` and is still held, by where.
  const script = async (on) => {
    const all = [['page', (m, p) => cdp.send(m, p)], ...targets.map((x) => [x.name, (m, p) => to(x.s, m, p)])];
    for (const [name, send] of all) {
      if (on) { await send('HeapProfiler.enable'); await send('HeapProfiler.startSampling', { samplingInterval: 512 }); continue; }
      for (let i = 0; i < 3; i++) await send('HeapProfiler.collectGarbage');
      const { profile } = await send('HeapProfiler.stopSampling'), by = new Map();
      const walk = (n, up) => {
        const f = n.callFrame, at = `${f.functionName || '·'} ${f.url.split('/').pop().split('?')[0]}:${f.lineNumber + 1}`, path = [at, ...up];
        if (n.selfSize) { const k = path.slice(0, 7).join(' < '); by.set(k, (by.get(k) ?? 0) + n.selfSize); }
        for (const c of n.children) walk(c, path);
      };
      if (profile) walk(profile.head, []);
      for (const [k, v] of [...by].sort((a, b) => b[1] - a[1]).slice(0, 8)) console.log(`${name}: ${size(v).padStart(9)}  ${k}`);
    }
  };
  const read = async () => {
    // What stood before the clean-up is what a person's computer would hold.
    const loose = await engine.evaluate(() => { const h = __held(); return { peak: h['GPU peak'], made: h['GPU made'], held: h['GPU bytes'], by: h.by }; });
    for (let i = 0; i < 3; i++) { await cdp.send('HeapProfiler.collectGarbage'); for (const x of targets) await to(x.s, 'HeapProfiler.collectGarbage'); await sleep(60); }
    const { kinds, by: _, errors, ...held } = await engine.evaluate(() => __held());
    if (errors.length) t.problems.push(`graphics error: ${errors[0]}`);
    const out = { ...held, 'GPU peak': loose.peak, 'GPU before clean-up': loose.held, 'GPU made': loose.made };
    out['page JS'] = (await cdp.send('Runtime.getHeapUsage')).usedSize;
    for (const x of targets) { const u = (await to(x.s, 'Runtime.getHeapUsage')).usedSize; if (u) out[`${x.name} JS`] = u; }
    out.workers = (await root.send('Target.getTargets')).targetInfos.filter((x) => x.type === 'worker').length;
    const m = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((x) => [x.name, x.value]));
    Object.assign(out, { 'page elements': m.Nodes, 'page listeners': m.JSEventListeners });
    if (gpu) { const f = execFileSync('footprint', ['-p', gpu, '-f', 'bytes']).toString().match(/Footprint: (\d+) B/); if (f) out['GPU process'] = +f[1]; }
    return { out, kinds, by: loose.by };
  };
  return Object.assign(read, { script });
}

/** The rise a round, by the median of every pair, so one odd round does not count. */
function rise(v) {
  const s = [];
  for (let i = 0; i < v.length; i++) for (let j = i + 1; j < v.length; j++) s.push((v[j] - v[i]) / (j - i));
  return s.sort((a, b) => a - b)[s.length >> 1] ?? 0;
}
const size = (v) => (Math.abs(v) >= 1048576 ? `${(v / 1048576).toFixed(1)} MB` : Math.abs(v) >= 1024 ? `${(v / 1024).toFixed(1)} KB` : `${+v.toFixed(1)}`);
const COUNTS = /objects|workers|made|elements|listeners|^engine blocks$|^(?!engine).*: /, show = (k, v) => (COUNTS.test(k) ? String(+v.toFixed(1)) : size(v));
/** More than this a round is a leak. The dev server's build of the page fills tables of its own at first (0.1 MB a round), and a drag that is undone leaves its shape for peers (3 KB). */
const FEW = { 'engine in use': 8192, 'engine blocks': 60, 'GPU bytes': 4096, 'GPU objects': 0.4, 'page JS': 200000, 'engine worker JS': 40000, 'model worker JS': 40000, workers: 0.2, 'page elements': 1, 'page listeners': 0.4 };

async function soak(name) {
  const scene = SCENES[name], profile = `/tmp/iron-soak-${process.pid}-${name.replace(/\W/g, '-')}`;
  const c = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', `--iron-soak=${profile}`] });
  try {
    const t = await open(c, scene.live);
    await scene.once?.(t);
    await scene.round(t);
    const read = await reader(t, { profile }), seen = [];
    if (process.env.TRACE) {
      let engine;
      for (const w of t.p.workers()) if (await w.evaluate(() => !!globalThis.__held).catch(() => false)) engine = w;
      const oneIn = 16;
      await scene.round(t); await scene.round(t);
      await read.script(true);
      for (let i = 0; i < 9; i++) { await engine.evaluate(([n, i]) => __trace(n, i), [oneIn, i]); await scene.round(t); }
      await engine.evaluate(() => __trace(0, 9));
      for (const [where, [n, bytes]] of await engine.evaluate((n) => __kept(n), oneIn)) console.log(`${String(n).padStart(7)} blocks ${size(bytes).padStart(9)}  ${where}`);
      await read.script(false);
      return { name, rising: [], lines: [], kinds: [], problems: t.problems, seen };
    }
    let late, lines, rising;
    // What seems to rise may be a cache still filling: go on three times as long before saying so.
    for (const more of [ROUNDS, 2 * ROUNDS]) {
      for (let i = 0; i < more; i++) { await scene.round(t); await sleep(250); seen.push(await read()); }
      late = more === ROUNDS ? seen.slice(Math.min(WARM, ROUNDS >> 1)) : seen.slice(-more);
      [lines, rising] = [[], []];
      for (const k in late[0].out) {
        const v = late.map((s) => s.out[k]), by = rise(v);
        // The last rounds are all above the first ones: anything less is noise.
        const third = Math.ceil(v.length / 3), few = FEW[k] * (scene.keeps ?? 1);
        const leak = k in FEW && by > few && Math.min(...v.slice(-third)) > Math.max(...v.slice(0, third));
        if (leak) rising.push(`${k} +${show(k, by)} a round`);
        lines.push([k, show(k, seen[0].out[k]), show(k, v[0]), show(k, v.at(-1)), `${by >= 0 ? '+' : ''}${show(k, by)}`, leak ? 'RISES' : '']);
      }
      if (!rising.length || scene.rises) break;
    }
    const all = new Set(late.flatMap((s) => Object.keys(s.kinds)));
    const kinds = [...all].map((k) => { const v = late.map((s) => s.kinds[k] ?? 0); return [k, v[0], v.at(-1), rise(v)]; }).filter((k) => k[3] > 0.2 && k[2] > k[1]).sort((a, b) => b[3] - a[3]);
    return { name, rises: scene.rises, rising, lines, kinds, problems: t.problems, seen };
  } catch (e) { return { name, rising: [], lines: [], kinds: [], problems: [String(e.stack).slice(0, 400)], seen: [] }; } finally { await c.close(); }
}

const only = process.env.SCENES?.split(',').map((s) => s.trim()), todo = Object.keys(SCENES).filter((n) => !only || only.includes(n)), results = [];
await Promise.all(Array.from({ length: +(process.env.JOBS || 7) }, async () => {
  for (let n; (n = todo.shift()); ) {
    const r = await soak(n);
    results.push(r);
    console.log(`\n== ${n}: ${r.problems.length ? `FAIL ${r.problems[0]}` : r.rising.length ? `${r.rises ? 'rises, as it should' : 'RISES'}: ${r.rising.join('; ')}` : 'level'}`);
    if (process.env.ALL || r.rising.length) for (const l of r.lines) console.log(`  ${l[0].padEnd(22)}${l.slice(1).map((x) => String(x).padStart(12)).join('')}`);
    if (process.env.ALL && r.seen.length) for (const i of [0, r.seen.length - 1]) console.log(`    made ${i ? 'in the last round' : 'until the first reading'}: ${Object.entries(r.seen[i].by).sort((a, b) => b[1][1] - a[1][1]).slice(0, 7).map(([k, [n, b]]) => `${k} ${n} × = ${size(b)}`).join('; ')}`);
    for (const k of r.kinds.slice(0, 12)) console.log(`    ${k[0]}: ${show(k[0], k[1])} to ${show(k[0], k[2])}, +${show(k[0], k[3])} a round`);
  }
}));
if (process.env.OUT) writeFileSync(process.env.OUT, JSON.stringify(results));
const bad = results.filter((r) => r.problems.length || (r.rising.length && !r.rises));
console.log(bad.length ? `\nFAIL soak: ${bad.map((r) => r.name).join(', ')}` : '\nPASS soak');
process.exit(bad.length ? 1 : 0);
