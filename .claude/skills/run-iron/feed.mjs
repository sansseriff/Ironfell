// A feed (plans/specs/shared-memory.md §4): 100,000 particles that run beside the page. They move and answer an input, undo brings back
// the input and not them, a hidden page has none worked out, an error or a loop without end leaves the last frame and the page alive,
// a program reads them, and a deleted one is gone. BASE.
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.IRON_URL || process.env.BASE || 'http://localhost:5185/Ironfell/', N = +(process.env.N || 100_000);
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [], sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const say = (ok, what) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`); if (!ok) problems.push(what); };
const p = await b.newPage({ viewport: { width: 1200, height: 900 } });
p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
p.on('console', (m) => { if (/panicked|GPUValidation/.test(m.text())) problems.push(m.text().slice(0, 300)); });
await p.goto(BASE + '?new=empty');
await p.waitForFunction(() => window.__documentOpened && window.__iron?.scope().current, null, { timeout: 12_000 });
const run = (code) => p.evaluate(async (c) => { const r = await __iron.code.run(c); if (!r.ok) throw Error(JSON.stringify(r).slice(0, 900)); return r.returned; }, code);
const edit = (xml) => p.evaluate(async (x) => { const r = await __iron.edit(`<edit>${x}</edit>`); if (!r.ok) throw Error(JSON.stringify(r)); }, xml);

// Falls, bounces, and says how many frames it made and what it was told.
const source = `defineFeed(({ gravity }) => {
  const n = ${N}, xy = new Float32Array(2 * n), vy = new Float32Array(n); let made = 0;
  for (let i = 0; i < n; i++) { xy[2 * i] = 600 * ((i * 0.618034) % 1); xy[2 * i + 1] = 300 * ((i * 0.754878) % 1); }
  return (dt) => {
    const g = gravity(); if (g === 13) throw new Error('unlucky'); while (g === 14);
    if (g === 15) return;
    for (let i = 0; i < n; i++) { vy[i] += g * dt; xy[2 * i + 1] += vy[i] * dt; if (xy[2 * i + 1] > 600) { xy[2 * i + 1] = 600; vy[i] *= -0.5; } }
    return { xy, made: ++made, g };
  };
})`;
const ids = await run(`const page = (await iron.index()).compositions.find((c) => c.dims === '2d').id, tx = await iron.tx();
  const gravity = tx.createParam(page, 'gravity', 100), feed = tx.createFeed(page, { name: 'particles', inputs: { gravity }, source: ${JSON.stringify(source)} });
  const dots = tx.createPoints(page, { name: 'dots', xy: feed.out('xy'), diameter: 1.5, color: '#1c7ed6' });
  tx.createNode(page, 'text', { name: 'made', x: 0, y: 640, content: tx.out(feed, 'made') });
  const m = tx.createCodeModel(page, { name: 'low', inputs: { xy: feed.out('xy') }, source: 'defineModel(({ xy }) => ({ outputs: { n: () => xy()?.length ?? 0 } }))' });
  const other = tx.createComposition('Other');
  tx.createNode(page, 'text', { name: 'n', x: 0, y: 660, content: m.out('n') });
  const r = await tx.commit('feed'); if (!r.ok) throw Error(JSON.stringify(r.errors));
  return { page: String(page), gravity: gravity.id, feed: feed.id, model: m.id, dots: dots.id, other: other.id };`);
const leaf = (id, leaf) => p.evaluate(async ([id, leaf]) => (await __iron.command({ op: 'leaf_json', nodes: [id], leaf }))[id], [id, leaf]);
const now = async () => ({ made: +(await leaf(ids.feed, 'query.value.data.made')), g: +(await leaf(ids.feed, 'query.value.data.g')), stale: await leaf(ids.feed, 'query.stale'), status: await leaf(ids.feed, 'query.status'), error: await leaf(ids.feed, 'query.error') });
const set = (g) => edit(`<set id="${ids.gravity}" value="${g}"/>`);
const shot = async () => (await p.screenshot({ clip: { x: 300, y: 100, width: 600, height: 700 } })).toString('base64');
const stats = () => p.evaluate(() => __iron.command({ op: 'frame_stats' }));
await p.waitForTimeout(800);

const a = await now(), sa = await stats(), pa = await shot(); await sleep(2000); const z = await now(), sz = await stats(), pz = await shot();
say(z.made - a.made > 60 && z.status === 'ready' && z.stale === false && pa !== pz, `${N} particles move: ${(z.made - a.made) / 2} frames a second, ${sz.ticks - sa.ticks} ticks, ${z.status}${z.stale ? ' and stale' : ''}${pa === pz ? ', and the picture stands' : ''}`);
const per = (k) => +((sz.work[k] - sa.work[k]) / (sz.ticks - sa.ticks)).toFixed(2);
console.log('     a tick, ms:', Object.keys(sz.work).filter((k) => /_ms$/.test(k) && per(k) > 0.02).map((k) => `${k} ${per(k)}`).join(', '), '| point bytes', per('point_bytes'));
const low = await leaf(ids.model, 'query.value.data');
say(low.n === 2 * N, `a program reads the frame: ${low.n} numbers`);

await set(-300); await sleep(400); const up = await now();
say(up.g === -300 && up.made > z.made && !up.stale, `a new gravity shows in frame ${up.made}, of the same run`);
await p.evaluate(() => __iron.undo()); await sleep(300); const un = await now();
say(un.g === 100 && un.made > up.made, `undo brings back the gravity (${un.g}) and not the particles (frame ${un.made})`);
const saved = await p.evaluate(() => __iron.save());
say(saved.length < 30_000, `no frame is in the file: ${saved.length} characters`);

await set(15); await sleep(300); const r0 = await now(), s0 = await stats(); await sleep(700); const r1 = await now(), s1 = await stats();
say(r1.made === r0.made && s1.ticks - s0.ticks < 3 && r1.status === 'ready' && !r1.stale, `it rests when it gives nothing: ${s1.ticks - s0.ticks} ticks in 0.7 s`);
await set(13); await sleep(300); const e = await now();
say(e.status === 'error' && e.error === 'unlucky' && e.stale === true && e.made === r1.made, `an error leaves the last frame, marked stale: "${e.error}"`);
await set(100); await sleep(400); const back = await now();
say(back.status === 'ready' && back.error === '' && back.made > e.made && !back.stale, 'and it goes on when an input changes');

await set(14); await sleep(300); const h0 = await now(), t0 = await stats(); await edit(`<set id="${ids.dots}" x="5"/>`); await sleep(500); const h1 = await now(), t1 = await stats();
say(h1.made - h0.made < 2 && h1.status === 'pending' && h1.stale === true && t1.ticks > t0.ticks && +(await leaf(ids.dots, 'transform2d.x')) === 5, 'one that never ends holds up nothing');
await run(`const tx = await iron.tx(); tx.set('${ids.feed}', { 'query.source': ${JSON.stringify(source.replace('g === 14', 'false'))} }); const r = await tx.commit('mend'); if (!r.ok) throw Error(JSON.stringify(r.errors));`); await sleep(500);
const mended = await now();
say(mended.status === 'ready' && mended.made < h1.made && mended.made > 5, `another source begins again: frame ${mended.made}`);

// Another page in front: the particles wait where they are.
await p.evaluate(([page, other]) => { const at = __dock.panels.find((x) => x.params?.spec?.source === page || x.id === 'viewer'); __dock.addPanel({ id: 'other', component: 'view', title: 'other', params: { spec: { source: other, notation: 'composition' } }, position: { referencePanel: at.id, direction: 'within' } }); window.__front = at.id; }, [ids.page, ids.other]);
await sleep(500);
// Asked for by name, a value is worked out; so the count of what was sent to the card tells it, and then the frame it goes on from.
const q0 = await stats(); await sleep(700); const q1 = await stats();
say(q1.work.point_bytes === q0.work.point_bytes && q1.ticks - q0.ticks < 3, `hidden, it rests: ${q1.ticks - q0.ticks} ticks in 0.7 s`);
const m0 = await now(); await sleep(700); const m1 = await now();
await p.evaluate(() => __dock.getPanel(window.__front).api.setActive()); await sleep(500); const m2 = await now();
say(m1.made - m0.made < 3 && m2.made > m1.made + 10, `none was worked out meanwhile (${m1.made - m0.made}), and it goes on: ${m2.made - m1.made}`);

const count = () => p.workers().filter((w) => w.url().includes('feed_worker')).length, had = count();
await edit(`<delete id="${ids.dots}"/><delete id="${ids.model}"/><delete id="${ids.feed}"/>`); await sleep(300);
say(count() < had || had === 0, `deleted, its worker is ended: ${had} and then ${count()}`);
await p.evaluate(() => __iron.undo()); await sleep(600); const re = await now();
say(re.status === 'ready' && re.made > 5 && re.made < m2.made, `undeleted, it begins again: frame ${re.made}`);
// What is in an input stays the kind it is; a point that is nowhere takes no other with it; one whose setup failed is set up again.
await edit(`<delete id="${ids.dots}"/><delete id="${ids.model}"/><delete id="${ids.feed}"/>`);
const more = await run(`const page = '${ids.page}', tx = await iron.tx(), k = tx.createParam(page, 'k', 1);
  const m = tx.createCodeModel(page, { name: 'grid', inputs: { k }, source: 'defineModel(({ k }) => ({ outputs: { start: () => Float32Array.of(k(), 5, 6) } }))' });
  const f = tx.createFeed(page, { name: 'bad', inputs: { k, start: m.out('start') }, source: \`defineFeed(({ k, start }) => {
    if (k() === 0) throw new Error('not yet');
    return () => ({ kind: start().constructor.name, first: start()[0], xy: Float32Array.from({ length: 2000 }, (_, i) => (i < 2 || i === 500 ? NaN : (i * 37) % 600)) }); })\` });
  const d = tx.createPoints(page, { name: 'gappy', xy: f.out('xy'), diameter: 6, color: '#e8590c' });
  tx.createNode(page, 'text', { name: 'kind', x: 0, y: 680, content: f.out('kind') });
  const r = await tx.commit('more'); if (!r.ok) throw Error(JSON.stringify(r.errors));
  return { k: k.id, f: f.id, d: d.id };`);
await sleep(700);
const out = (id, name) => leaf(id, 'query.value.data.' + name), before = await p.evaluate(() => __iron.command({ op: 'frame_stats' }));
await edit(`<set id="${more.d}" stroke.width="7"/>`); await sleep(400);
const box = await leaf(more.d, 'path.d'), after = await p.evaluate(() => __iron.command({ op: 'frame_stats' }));
say(await out(more.f, 'kind') === 'Float32Array' && +(await out(more.f, 'first')) === 1, `a typed array comes to it as one: ${await out(more.f, 'kind')}`);
const inst = (after.work.point_instances - before.work.point_instances) / (after.work.point_draws - before.work.point_draws);
say(inst === 998 && (await leaf(more.f, 'query.error')) === '', `two points of 1000 are nowhere, and ${inst} are drawn: ${box}`);
await edit(`<set id="${more.f}" query.source="${'defineFeed(({ k }) => { if (k() === 0) throw new Error("not yet"); return () => ({ first: k() }); })'.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/>/g, '&gt;')}"/><set id="${more.k}" value="0"/>`); await sleep(400);
const no = await leaf(more.f, 'query.error');
await edit(`<set id="${more.k}" value="3"/>`); await sleep(400);
say(no === 'not yet' && +(await out(more.f, 'first')) === 3 && (await leaf(more.f, 'query.status')) === 'ready', `one whose setup failed ("${no}") is set up when an input changes`);

// In a part placed three times each has its own, and takes it along.
const part = await p.evaluate(async (page) => {
  const src = 'defineFeed(({ g }) =&gt; { let n = 0; return () =&gt; ({ n: ++n, g: g() }); })';
  const r = await __iron.edit(`<edit><library name="library"><definition id="$def" name="ticker"><port_spec id="$g" name="g" kind="value" dir="in" signal="1"/><query id="$f" name="f" model="feed:js" debounce="0" source="${src}" input="{= record(g: $g.port.signal)}" initial="{= record(data: record())}"/><template notation="free"><text name="n" content="{= get(get($f, 'data', record()), 'g', 0) + ' ' + (get(get($f, 'data', record()), 'n', 0) > 2 ? 'runs' : 'stands')}"/></template></definition></library>${[1, 2, 3].map((g) => `<place id="$u${g}" def="$def" in="${page}" name="t${g}" x="0" y="${680 + 20 * g}" g="${g}"/>`).join('')}</edit>`);
  if (!r.ok) throw Error(JSON.stringify(r));
  return r.aliases ?? r.ids ?? r;
}, ids.page);
await sleep(800);
const three = count(), says = async (id) => leaf(id, 'query.value.data.n');
say(three === 4 && !(await says(part.$f)), `in a part placed three times each has its own, and its definition none: ${three} feeds`);
// What an agent is told, on a page that nobody sees: why a feed failed, its first frame, though its setup is slow, and what is not points.
const agent = await run(`const slow = "const xy = new Float32Array(4000).fill(9), till = performance.now() + 400; while (performance.now() < till);";
  const tx = await iron.tx(), page = '${ids.other}', f = tx.createFeed(page, { name: 'mine', source: 'defineFeed(() => { ' + slow + ' return () => ({ xy ) }); })' });
  const d = tx.createPoints(page, { name: 'mine drawn', xy: f.out('xy') }), bad = await tx.commit('wrong');
  const { rev } = await iron.source.read(f.id), [listed] = (await iron.source.list({ name: 'mine' })).sources;
  const fix = await iron.tx(); fix.editModel(f.id, '({ xy ) })', '({ xy })', { rev }); const good = await fix.commit('right');
  const index = (await iron.index()).codeModels.find((m) => m.id === f.id);
  const list = await iron.tx(); list.setCodeModel(f.id, { source: 'defineFeed(() => () => ({ xy: [1, 2] }))' }); await list.commit('a list');
  return { bad, listed, good, index, points: await iron.get(d.id) };`);
const told = (r) => r.codeModels.find((m) => m.id === agent.index.id) ?? {};
say(agent.bad.ok && told(agent.bad).status === 'error' && !!told(agent.bad).error && agent.listed.kind === 'feed', `a commit says why a feed failed: ${told(agent.bad).error}`);
say(told(agent.good).status === 'ready' && told(agent.good).dataKeys[0] === 'xy' && agent.index.dataKeys[0] === 'xy', 'mended by a guarded edit, a commit waits for its first frame');
say(/points are a Float32Array/.test(JSON.stringify(agent.points)), `a list is not points: ${agent.points.leaves['path.d'].error}`);
// One that has nothing to say while a clock moves its input; one replaced that waits before it is asked; one behind a program that an edit reaches.
const owed = await run(`const page = '${ids.page}', spin = (ms) => 'for (const till = performance.now() + ' + ms + '; performance.now() < till;);', timed = async (tx) => { const t = performance.now(), r = await tx.commit('owed'); return { ms: Math.round(performance.now() - t), late: !!r.timedOut, models: r.codeModels.map((m) => [m.id, m.error ?? '']) }; };
  let tx = await iron.tx(); const c = tx.createCodeModel(page, { name: 'runs', source: 'defineModel(({}, ui) => { const n = ui.state(0); ui.tick(() => n.set(n() + 1)); return { outputs: { n: () => n() } }; })' }), s = tx.createFeed(page, { name: 'silent', inputs: { n: c.out('n') }, source: 'defineFeed(({ n }) => () => { ' + spin(150) + ' })' });
  tx.createNode(page, 'text', { name: 'silence', x: 0, y: 760, content: s.out('n') }); const silent = await timed(tx);
  tx = await iron.tx(); tx.delete(s); tx.delete(c); await tx.commit('gone');
  tx = await iron.tx(); const k = tx.createParam(page, 'k2', 1), f = tx.createFeed(page, { name: 'one', inputs: { k }, source: 'defineFeed(({ k }) => () => { ' + spin(100) + ' if (k() === 1) throw Error("one"); return { n: k() }; })' }), a = tx.createCodeModel(page, { name: 'behind', inputs: { k, n: f.out('n') }, source: 'defineModel(({ k, n }) => ({ outputs: { v: () => k() + n() } }))' });
  tx.createNode(page, 'text', { name: 'v', x: 0, y: 780, content: a.out('v') }); await tx.commit('make');
  tx = await iron.tx(); tx.setParam(k, 2); const behind = await timed(tx);
  tx = await iron.tx(); tx.set(f, { 'query.debounce': 0.4 }); tx.setCodeModel(f, { source: 'defineFeed(() => () => { throw Error("another") })' }); const replaced = await timed(tx);
  tx = await iron.tx(); const p = tx.createCodeModel('${ids.other}', { name: 'eight', source: 'defineModel(() => ({ outputs: { n: () => 8 } }))' }), h = tx.createFeed('${ids.other}', { name: 'reads eight', inputs: { n: p.out('n') }, source: 'defineFeed(({ n }) => () => { ' + spin(150) + ' throw Error("not " + n()); })' }); const made = await timed(tx);
  return { silent, behind, replaced, made, f: f.id, a: a.id, h: h.id };`);
say(owed.made.models.some(([id, e]) => id === owed.h && /not 8/.test(e)), `made with the program that it reads, and seen by nobody: ${JSON.stringify(owed.made.models)}`);
say(!owed.silent.late && owed.silent.ms < 2000, `one that rests while its input goes on moving is waited for once: ${owed.silent.ms} ms`);
say(owed.behind.models.length === 1 && owed.behind.models[0][0] === owed.a, `an edit that reaches one says nothing of it: ${JSON.stringify(owed.behind.models)}`);
say(owed.replaced.models.some(([id, e]) => id === owed.f && /another/.test(e)), `another source is waited for, though it is asked later: ${owed.replaced.ms} ms, ${JSON.stringify(owed.replaced.models)}`);
// A later edit: on the hidden page; of an input that a clock moves; one that makes the feed fail. And what is no program is not listed as one.
const later = await run(`const timed = async (tx) => { const t = performance.now(), r = await tx.commit('later'); return { ...r, ms: Math.round(performance.now() - t) }; }, wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const make = async (page, name) => { const tx = await iron.tx(), k = tx.createParam(page, name + ' k', 1); const f = tx.createFeed(page, { name, inputs: { k }, source: 'defineFeed(({ k }) => () => { if (k() === 9) throw new Error("nine"); return { k: k(), xy: Float32Array.of(k(), 2) }; })' }); tx.createPoints(page, { name: name + ' drawn', xy: f.out('xy') }); await tx.commit(name); await wait(700); return [k.id, f.id]; };
  const [hk, hf] = await make('${ids.other}', 'unseen'), [sk, sf] = await make('${ids.page}', 'seen');
  let tx = await iron.tx(); tx.setParam(hk, 2); const hidden = await timed(tx); await iron.get(hf); await wait(300); const at = (await iron.get(hf)).data;
  tx = await iron.tx(); tx.setParam(sk, 9); const fails = await timed(tx); await wait(200); const why = (await iron.index()).codeModels.find((m) => m.id === sf).error;
  tx = await iron.tx(); const c = tx.createCodeModel('${ids.page}', { name: 'ticks', source: 'defineModel(({}, ui) => { const n = ui.state(0); ui.tick(() => n.set(n() + 1)); return { outputs: { n: () => n() } }; })' }), g = tx.createFeed('${ids.page}', { name: 'follows', inputs: { n: c.out('n') }, source: 'defineFeed(({ n }) => () => ({ n: n() }))' }); tx.createNode('${ids.page}', 'text', { name: 'shows', x: 0, y: 760, content: g.out('n') });
  const clock = await timed(tx), index = await iron.index(), shot = await iron.capture('${ids.page}').then(() => 'taken', (e) => String(e));
  tx = await iron.tx(); const slow = tx.createFeed('${ids.page}', { name: 'fails slowly', inputs: { n: c.out('n') }, source: 'defineFeed(({ n }) => () => { for (const t = performance.now() + 40; performance.now() < t;); throw new Error("slowly " + (n() > 0)); })' }); tx.createNode('${ids.page}', 'text', { name: 'shows too', x: 0, y: 780, content: slow.out('n') });
  const failing = (await timed(tx)).codeModels.find((m) => m.id === slow.id); await wait(500); const [still] = (await iron.source.list({ name: 'fails slowly' })).sources;
  return { hidden, at, hf, fails, why, sf, clock, shot, failing, still, listed: index.codeModels.map((m) => m.name), others: index.otherNodes.map((n) => n.name) };`);
say(!later.hidden.timedOut && later.at?.k === 2 && later.hidden.ms < 1000, `an edit of a hidden feed's input waits for nothing, ${later.hidden.ms} ms, and who asks for it has it: ${later.at?.k}`);
say(later.why === 'nine' && later.fails.ms < 1000, `nor does one that makes it fail, ${later.fails.ms} ms, and the index says why: ${later.why}`);
say(!later.clock.timedOut && later.clock.ms < 3000 && later.shot === 'taken', `one whose input never rests is not waited for: ${later.clock.ms} ms, a picture ${later.shot}`);
say(later.failing?.error === 'slowly true' && later.still?.error === 'slowly true', `nor is its failure kept back: ${later.failing?.error}, ${later.still?.error}`);
say(later.listed.includes('seen') && later.listed.includes('ticks') && !later.listed.includes('Other') && !later.listed.includes('n') && later.others.includes('n'), `only programs are listed as programs: ${later.listed}`);
await b.close();
console.log(problems.length ? `FAIL ${problems.join('; ')}` : 'PASS a feed');
process.exit(problems.length ? 1 : 0);
