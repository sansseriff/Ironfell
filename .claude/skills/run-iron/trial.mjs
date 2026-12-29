// iron.trial (plans/specs/library-code.md): three walkthroughs of algorithms, tested as software is, at every step, by a script that commits
// nothing. BASE.
import { createRequire } from 'node:module'; import { readFileSync } from 'node:fs';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.IRON_URL || process.env.BASE || 'http://localhost:5185/Ironfell/';
const b = await chromium.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [], say = (ok, what) => { console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`); if (!ok) problems.push(what); };
const p = await b.newPage({ viewport: { width: 1300, height: 800 } });
p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
await p.goto(BASE + '?new=empty');
await p.waitForFunction(() => window.__documentOpened && window.__iron?.scope().current, null, { timeout: 12_000 });
const run = async (code) => { const r = await p.evaluate((c) => __iron.code.run(c), code); if (!r.ok) throw Error(JSON.stringify(r).slice(0, 900)); return r.returned; };
const source = (name) => readFileSync(new URL(`../../../plans/notes/walkthroughs/trial/${name}.js`, import.meta.url), 'utf8');
const ids = await run(`const page = (await iron.index()).compositions.find((c) => c.dims === '2d').id, tx = await iron.tx(), at = tx.createParam(page, 'at', 20.3), ids = {};
  for (const [name, source] of Object.entries(${JSON.stringify(Object.fromEntries(['rbtree', 'hashtable', 'lru'].map((n) => [n, source(n)])))})) { const m = tx.createCodeModel(page, { name, inputs: { at }, source }); ids[name] = m; }
  const r = await tx.commit('walkthroughs'); if (!r.ok || r.codeModels.some((m) => m.error)) throw Error(JSON.stringify(r)); return Object.fromEntries(Object.entries(ids).map(([k, v]) => [k, v.id]));`);
// A script says what must hold at every step, of the data and of the picture of it.
const tree = await run(`const before = (await iron.runIdentity()).version, t = await iron.trial('${ids.rbtree}'), wrong = [], began = performance.now(), begins = t.outputs.state.note;
  for (let at = 0; at <= t.outputs.last; at++) {
    const { tree: { nodes, root }, note } = t.set({ at }).outputs.state, s = t.shapes, keys = Object.keys(nodes).map(Number).sort((a, b) => a - b), bad = (what) => wrong.push(at + ': ' + what);
    const walk = (v) => (v === null ? [] : [...walk(nodes[v].left), v, ...walk(nodes[v].right)]);
    if (walk(root).join() !== keys.join()) bad('out of order');
    keys.forEach((k, i) => {
      const shape = s['node' + k];
      if (i && !(s['node' + keys[i - 1]].x < shape.x)) bad(k + ' stands on the wrong side');
      if ((shape.fill === t.color('#dc2626')) !== nodes[k].red) bad(k + ' has the wrong colour');
      if (nodes[k].parent !== null && !s['join-node' + nodes[k].parent + '-node' + k]) bad(k + ' has no line to its parent');
    });
    if (s.note.content !== note) bad('says something else');
  }
  // At rest it is a red-black tree.
  const { nodes, root } = t.outputs.state.tree, blacks = (v) => { if (v === null) return 1; const n = nodes[v], l = blacks(n.left), r = blacks(n.right); if (l !== r || (n.red && [n.left, n.right].some((c) => c !== null && nodes[c].red))) wrong.push('no red-black tree at ' + v); return l + (n.red ? 0 : 1); };
  blacks(root);
  return { begins, steps: t.outputs.last + 1, wrong, ms: performance.now() - began, same: before === (await iron.runIdentity()).version };`);
say(tree.begins.length > 9 && tree.steps === 63 && !tree.wrong.length, `a red-black tree at each of its ${tree.steps} steps, in ${tree.ms.toFixed(0)} ms: ${tree.wrong.slice(0, 3).join('; ') || 'nothing wrong'}`);
say(tree.same, 'and the document is as it was');
const lru = await run(`const t = await iron.trial('${ids.lru}'), wrong = [];
  for (let at = 0; at <= t.outputs.last; at += 0.25) { const s = t.set({ at }).shapes; for (const k in s) if (/^(next|prev)-/.test(k) && s[k].opacity > 0.99 && s[k].d === 'M0 0') wrong.push(at + ' ' + k); }
  const { nodes, map } = t.outputs.state, order = []; for (let k = nodes.head.next; k !== 'tail'; k = nodes[k].next) order.push(k);
  return { wrong, order: order.join(''), back: Object.keys(map).sort().join('') };`);
say(!lru.wrong.length && lru.order.length === 4 && [...lru.order].sort().join('') === lru.back, `a cache whose list and map agree: ${lru.order}, ${lru.back} ${lru.wrong.slice(0, 2)}`);
const text = await run(`const t = await iron.trial({ source: "import { half } from 'mine'; defineModel(({ x }, ui) => ({ outputs: { y: () => half(x()) }, scene: ui.circle({ key: 'c', cx: () => half(x()), cy: 0, r: 3, fill: '@series-1' }) }));" }, { inputs: { x: 8 }, modules: { mine: 'export const half = (x) => x / 2;' } });
  const was = [t.outputs.y, t.shapes.c.fill === t.color('@series-1')]; t.set({ x: 3 }); let why = ''; try { await iron.trial({ source: 'defineModel(() => { throw new Error("no") })' }); } catch (e) { why = e.message; } return [...was, t.shapes.c.x, why].join(' ');`);
say(text === '4 true 1.5 no', `a text, with library code that is not written yet: ${text}`);
const linked = await run(`const page = (await iron.index()).compositions[0].id, tx = await iron.tx(); tx.createModule('base', 'export const two = 2;');
  const a = tx.createCodeModel(page, { name: 'gives', source: 'defineModel(() => ({ outputs: { n: () => 42, list: () => Float32Array.of(1, 2) } }))' }), b = tx.createCodeModel(page, { name: 'takes', inputs: { n: a.out('n'), list: a.out('list') }, source: 'defineModel(({ n, list }) => ({ outputs: { v: () => 2 * n() + list().length } }))' });
  const all = tx.createCodeModel(page, { name: 'takes all', inputs: { a: a.out() }, source: 'defineModel(({ a }) => ({ outputs: { v: () => a().list instanceof Float32Array } }))' });
  await tx.commit('two'); const whole = await iron.trial(all).then((t) => t.outputs.v, (e) => /^trial: a of #/.test(e.message)), why = await iron.trial(b).then(() => 'nothing', (e) => e.message);
  const t = await iron.trial(b, { inputs: { ...(await iron.get(a.id)).data, list: Float32Array.of(1, 2) } }), u = await iron.trial({ source: "import { four } from 'new'; defineModel(() => ({ outputs: { v: four } }))" }, { modules: { new: "import { two } from 'base'; export const four = 2 * two;" } });
  return { why, whole, v: t.outputs.v, four: u.outputs.v };`);
say(/^trial: list, n of #/.test(linked.why) && linked.whole === true && linked.v === 86 && linked.four === 4, `what another program gives is asked for, and not guessed: ${linked.why.slice(0, 80)}…; new code imports the library's: ${linked.four}`);
await b.close();
console.log(problems.length ? `FAIL ${problems.join('; ')}` : 'PASS trial');
process.exit(problems.length ? 1 : 0);
