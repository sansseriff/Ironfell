// The demo's page "how iron works" (src-ui/demo/how-iron-works), tested with iron.trial at every step of every flow in both places: what a
// step says it changes is marked and nothing else is, its packet runs between the blocks it names, and nothing lies over anything. BASE.
import { createRequire } from 'node:module'; import { readFileSync } from 'node:fs';
import { blocks, flows, places } from '../../../src-ui/demo/how-iron-works/parts.module.js';
import { MODULES, script } from '../../../src-ui/demo/how-iron-works/put-in.mjs';
const { chromium } = createRequire(import.meta.url)('playwright-core');
const BASE = process.env.IRON_URL || process.env.BASE || 'http://localhost:5185/Ironfell/';
const b = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const problems = [], say = (wrong, what) => { console.log(`${wrong.length ? 'FAIL' : 'ok  '} ${what}${wrong.length ? `: ${wrong.length} wrong, ${wrong.slice(0, 5).join('; ')}` : ''}`); if (wrong.length) problems.push(what); };
const p = await b.newPage({ viewport: { width: 1300, height: 800 } });
p.on('pageerror', (e) => problems.push(`page error: ${e.message}`));
await p.goto(BASE + '?new=empty');
await p.waitForFunction(() => window.__documentOpened && window.__iron?.scope().current, null, { timeout: 12_000 });
const run = async (code) => { const r = await p.evaluate((c) => __iron.code.run(c), code); if (!r.ok) throw Error(JSON.stringify(r).slice(0, 900)); return r.returned; };
const made = await run(script()), { model } = made['how iron works'];

// What each step has to show, from the content alone: [flow, place, step, go, in, [block.row, text]…].
const steps = flows.flatMap((f) => Object.keys(places).flatMap((place) => (f.missing?.[place] ? [{}] : f.steps).map((s, k) => ({ flow: f.id, place, at: k + 1, go: s.go ?? [], lit: [...new Set(s.go ?? (s.in ? [s.in] : []))], packet: s.packet ?? '', say: s.say ?? f.missing[place],
  marks: Object.entries(s.change ?? {}).flatMap(([block, rows]) => Object.entries(rows).map(([row, t]) => [`${block}-${row}`, [t].flat()[0].replace(' ▦', '')])) }))));
const r = await run(`const steps = ${JSON.stringify(steps)}, ids = ${JSON.stringify(blocks.map((b) => b.id))}, t = await iron.trial('${model}'), began = performance.now();
  const ruler = await iron.trial({ source: 'defineModel(({ of }, ui) => ({ outputs: { box: () => { const { content, fontSize, fontWeight } = of(); return ui.measure(content, { fontSize, fontWeight }); } }, scene: [] }))' }, { inputs: { of: { content: '' } } });
  const wrong = { blocks: [], texts: [], marks: [], lit: [], packets: [], links: [], words: [], again: [] }, known = new Map(), accent = t.color('@accent');
  const width = (s) => { const k = [s.content, s.fontSize, s.fontWeight].join(); if (!known.has(k)) known.set(k, ruler.set({ of: { content: s.content, fontSize: s.fontSize, fontWeight: s.fontWeight ?? 400 } }).outputs.box.width); return known.get(k); };
  const box = (s) => s.kind === 'text' ? { x: s.x - (s.textAnchor === 'middle' ? width(s) / 2 : s.textAnchor === 'end' ? width(s) : 0), y: s.y - s.fontSize * 0.6, w: width(s), h: s.fontSize * 1.2 } : { x: s.x, y: s.y, w: s.width, h: s.height };
  const over = (a, b, by = 0) => a.x < b.x + b.w + by && b.x < a.x + a.w + by && a.y < b.y + b.h + by && b.y < a.y + a.h + by, inside = (a, b) => a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h;
  const go = ({ flow, place }, at) => { try { t.set({ flow, place, at }); return t.tick(1.2); } catch (e) { throw new Error([flow, place, at, e.message].join(' ')); } };
  for (const step of steps) for (const at of [step.at - 0.9, step.at - 0.6, step.at - 0.4, step.at]) {
    const s = go(step, at).shapes, o = t.outputs, say = (kind, what) => wrong[kind].push([step.flow, step.place, at.toFixed(1), what].join(' ')), here = Object.fromEntries(ids.map((id) => [id, box(s['block-' + id])]));
    // The blocks, and what stands in them. A text's key ends in its block, or in block and row.
    ids.forEach((id, i) => ids.slice(i + 1).forEach((other) => over(here[id], here[other], 8) && say('blocks', id + ' over ' + other)));
    const texts = Object.entries(s).filter(([, x]) => x.kind === 'text' && x.content && x.opacity > 0);
    for (const [key, x] of texts) { const id = key.match(/^(?:name|line|text|tag-text)-([a-z]+)/)?.[1]; if (id && !inside(box(x), here[id])) say('texts', key); if (!inside(box(x), { x: 20, y: 0, w: 1560, h: 895 })) say('texts', key + ' leaves the page'); }
    const loose = texts.filter(([key]) => !/^(name|line|text|tag-text|packet|left)-/.test(key)), solid = texts.filter(([key]) => !/^(packet|left)-/.test(key));
    loose.forEach(([key, x]) => ids.forEach((id) => over(box(x), here[id]) && say('texts', key + ' under ' + id)));
    solid.forEach(([key, x], i) => solid.slice(i + 1).forEach(([other, y]) => over(box(x), box(y)) && say('texts', key + ' over ' + other)));
    // Links keep clear of every block, but for their two ends, and of words.
    const layout = o.layout;
    for (const { from, to, points } of layout.links) points.slice(1).forEach(([X, Y], k) => { const [x, y] = points[k], line = { x: Math.min(x, X), y: Math.min(y, Y), w: Math.abs(X - x), h: Math.abs(Y - y) };
      for (const id of ids) if (over(line, here[id], id === from || id === to ? -1 : 5)) say('links', from + ' to ' + to + ' through ' + id);
      for (const [key, x] of loose) if (over(line, box(x))) say('words', from + ' to ' + to + ' over ' + key); });
    // The packet is one of this step's, and stands clear of the block it left and of the one it goes to.
    const q = o.packet, P = q && { x: q.x - q.w / 2, y: q.y - q.h / 2, w: q.w, h: q.h };
    if (!!q !== step.go.length > 0) say('packets', q ? 'one too many' : 'none');
    if (q) {
      if (q.from !== step.go[0] || q.to !== step.go.at(-1) || q.lines.join(' ') !== step.packet) say('packets', q.from + ' to ' + q.to + ': ' + q.lines);
      for (const id of [q.from, q.to]) if (over(P, here[id])) say('packets', 'over ' + id);
      if (step.go.length === 2) for (const id of ids) if (over(P, here[id])) say('packets', 'over ' + id);
      for (const [key, x] of loose) if (over(P, box(x))) say('words', 'packet over ' + key);
      if (step.go.slice(1).some((id, k) => !s['lit-' + step.go[k] + '-' + id])) say('lit', 'a link that is used is not lit');
    }
    if (at === step.at) {
      const marks = Object.keys(s).filter((k) => k.startsWith('mark-') && s[k].opacity > 0).map((k) => k.slice(5)).sort().join(), lit = ids.filter((id) => s['block-' + id].stroke === accent).sort().join();
      if (marks !== step.marks.map(([k]) => k).sort().join()) say('marks', marks || 'none');
      for (const [k, text] of step.marks) if (s['text-' + k].content !== text) say('marks', k + ' says ' + s['text-' + k].content);
      if (lit !== step.lit.sort().join()) say('lit', lit || 'none');
      if ([0, 1, 2].map((i) => s['say-' + i].content).filter(Boolean).join(' ') !== step.say) say('texts', 'the words are not all there');
    }
  }
  // From elsewhere, and from the start: the same picture.
  const far = steps.map((step, i) => [step, steps[(i * 7 + 11) % steps.length]]).filter((_, i) => i % 5 === 0);
  for (const [step, other] of far) for (const at of [step.at, step.at - 0.45]) {
    go(other, 0.3); const one = JSON.stringify(go(step, at).shapes), fresh = await iron.trial('${model}', { inputs: { flow: step.flow, place: step.place, at } }), two = JSON.stringify(fresh.shapes);
    const sorted = (x) => JSON.stringify(Object.entries(JSON.parse(x)).sort(([a], [b]) => a < b ? -1 : 1).map(([k, v]) => [k, Object.entries(v).filter(([, y]) => y !== '' && y !== null).sort(([a], [b]) => a < b ? -1 : 1)]));
    if (sorted(one) !== sorted(two)) { const [A, B] = [JSON.parse(one), JSON.parse(two)], k = [...new Set([...Object.keys(A), ...Object.keys(B)])].find((k) => JSON.stringify(A[k]) !== JSON.stringify(B[k])); wrong.again.push([step.flow, step.place, at, k, JSON.stringify(A[k]), JSON.stringify(B[k])].join(' ')); }
  }
  // What a person can do to it.
  const did = []; t.set({ flow: 'drag', place: 'web', at: 0 }); t.tick(1.2);
  const said = (what, ok) => { if (!ok) did.push(what); };
  t.act('on'); said('a step on', t.outputs.step === 1); t.act('play'); t.tick(2); said('playing goes on', t.outputs.played > 0.5 && t.outputs.label === 'Pause'); t.act('back'); said('a step back', t.outputs.step === 1 && t.outputs.label === 'Play');
  t.act('play'); t.tick(30); said('it stops at the end', t.outputs.step === t.outputs.last && t.outputs.label === 'Play'); t.act('play'); said('and begins again', t.outputs.step === 0);
  t.act('back'); t.act('about', { key: 'press-graph', phase: 'end' }); said('a press says more', t.shapes['about-name'].content === 'Graph'); t.act('choose', { flow: 'slow' }); said('another flow begins at its beginning', t.outputs.last === 4 && t.outputs.step === 0);
  t.set({ place: 'native' }); t.tick(0.3); const half = t.shapes['block-graph'].x; said('the blocks go to the other place', t.outputs.there === 'web' && half < 836 && half > 474);
  return { wrong, did, ms: Math.round(performance.now() - began) };`);
const n = `${steps.length} steps`;
say(r.wrong.blocks, `no block lies over another, in ${n} and between them (${r.ms} ms)`);
say(r.wrong.texts, 'no text leaves its block or lies over another');
say(r.wrong.links, 'no link runs through a block'); say(r.wrong.words, 'no link and no packet runs over words');
say(r.wrong.packets, 'each packet runs between the blocks that its step names'); say(r.wrong.lit, 'the blocks and links of a step are lit, and no other');
say(r.wrong.marks, 'what a step changes is marked, and nothing else'); say(r.wrong.again, 'a position is the same from wherever one comes'); say(r.did, 'drag, play, step, choose and press');
// How programs run: every step of its four stories, with its words, its packet and where it is decided.
const edge = await run(`const t = await iron.trial('${made['how programs run'].model}'), ruler = await iron.trial({ source: 'defineModel(({ of }, ui) => ({ outputs: { w: () => ui.measure(of().content, of()).width }, scene: [] }))' }, { inputs: { of: { content: '' } } }), wrong = []; let n = 0;
  const wide = (s) => ruler.set({ of: { content: s.content, fontSize: s.fontSize, fontWeight: s.fontWeight ?? 400 } }).outputs.w, ends = { '-who': 155, '-why': 345, '-so': 400 };
  for (const flow of ['slide', 'late', 'click', 'hang']) { t.set({ flow, at: 0 }); for (let k = 1; k <= t.outputs.last; k++) for (const at of [k - 0.3, k]) { n++;
    t.set({ at }); const s = t.shapes, L = t.outputs.layout.blocks, st = t.outputs.state, P = t.outputs.packet, say = (x) => wrong.push(flow + ' ' + at + ' ' + x);
    for (const [key, x] of Object.entries(s)) if (x.kind === 'text' && x.content && x.opacity > 0) { const w = wide(x), id = key.match(/^(?:name|line|text)-([a-z]+)/)?.[1], end = Object.keys(ends).find((e) => key.endsWith(e)); if (id && L[id] && x.x + w > L[id].x + L[id].w - 6) say(key + ' sticks out'); if (end && w > ends[end] || key === 'rule' && w > 915) say(key + ' is too long'); }
    if (!st.ask || !st.rule || !(st.of.length > 0) || !L[st.by]) say('asks nothing, or nobody decides');
    if (!!P !== !!st.go || P && P.lines.join(' ') !== st.packet) say('the packet: ' + P?.lines);
  } }
  return { n, wrong };`);
say(edge.wrong, `how programs run: ${edge.n} moments, words, packets and what is decided`);
// The page as it is saved in the demo, with a hand: it moves though the pointer stands still, and rests when it has come.
const hand = [], check = (ok, what) => { if (!ok) hand.push(what); };
await p.setViewportSize({ width: 1680, height: 1000 }); await p.goto(BASE + '?demo&layout=default'); await p.waitForFunction(() => window.__documentOpened);
const d = await run(`const i = await iron.index(), page = i.compositions.find((c) => c.name === 'how iron works').id, sources = (await iron.source.list({ limit: 200 })).sources, text = async (s) => { let out = [], from = 1, r; do { r = await iron.source.read(s.id, { from }); out.push(r.text); from = r.to + 1; } while (r.more); return out.join('\\n').replace(/^ *\\d+ \\| ?/gm, '').replace(/\\s+/g, ''); };
  return { page, model: i.codeModels.find((m) => m.composition === page).id, at: i.params.find((x) => x.name === 'at' && x.composition === page).id, saved: Object.fromEntries(await Promise.all(sources.filter((s) => s.name in ${JSON.stringify(MODULES)}).map(async (s) => [s.name, await text(s)]))) };`);
for (const [name, file] of Object.entries(MODULES)) check(d.saved[name] === readFileSync(new URL(`../../../src-ui/demo/how-iron-works/${file}.module.js`, import.meta.url), 'utf8').replace(/\s+/g, ''), `the saved ${name} is not the file's: run put-in.mjs`);
const panel = await p.evaluate((c) => { const { id } = __dock.panels.find((p) => p.params?.spec?.source === c); __dock.getPanel(id).api.setActive(); return id; }, d.page);
await p.waitForTimeout(700);
const box = await p.locator(`[data-panel-id="${panel}"]`).boundingBox(), camera = await p.evaluate((q) => __iron.command({ op: 'view_camera', panel: q }), panel), at = ([x, y]) => [box.x + box.width / 2 + (x - camera.x) * camera.zoom, box.y + box.height / 2 + (y - camera.y) * camera.zoom];
const press = async (q, to) => { await p.mouse.move(...at(q)); await p.waitForTimeout(60); await p.mouse.down(); if (to) await p.mouse.move(...at(to), { steps: 6 }); await p.mouse.up(); };
const now = () => run(`const of = async (key) => (await iron.query({ type: 'scene', model: '${d.model}' })).find((x) => x.key === key).bounds, data = (await iron.get('${d.model}')).data; return { step: data.step, played: data.played, there: data.there, x: (await of('block-graph'))[0], about: !!(await of('about-name')), at: (await iron.get('${d.at}')).leaves['let.value'].resolved }`);
await press([87, 962]); await p.waitForTimeout(1500); let q = await now(); check(q.played > 0.2, `Play with a still hand: ${q.played} of a step`);
await press([215, 962]); await p.waitForTimeout(200); await press([270, 962]); await p.waitForTimeout(200); q = await now(); check(Number.isInteger(q.at) && q.played === 0, `Step back and Step on: at ${q.at}`);
await press([900, 192]); await p.waitForTimeout(200); q = await now(); check(q.about, 'a press on a block says more');
await press([1500, 33]); await p.waitForTimeout(2200); q = await now(); check(q.there === 'native' && Math.abs(q.x - 443) < 3, `the other place: Graph at ${q.x}`);
const before = q.at; await press([330 + 1230 * before / 5, 962], [1300, 962]); await p.waitForTimeout(200); q = await now(); check(q.at > 3 && q.at < 5, `the slider: ${before} to ${q.at}`);
await p.keyboard.press('Meta+z'); await p.waitForTimeout(300); check((await now()).at === before, 'one undo takes the drag back');
await press([87, 962]); await p.waitForTimeout(300); await press([87, 962]); await p.waitForTimeout(300); const one = (await now()).played; await p.waitForTimeout(400); check(one === (await now()).played, 'Pause stops it');
say(hand, 'as saved in the demo, a hand can play, step, drag, press and undo it');
await b.close();
console.log(problems.length ? `FAIL ${problems.join('; ')}` : 'PASS diagram');
process.exit(problems.length ? 1 : 0);
