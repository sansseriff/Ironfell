// Reading a text while things change under it (narrative-panel.md §10): what the page shows is the document and the text up to where the reader is, whatever is
// edited, closed, copied or pulled meanwhile. BASE. The same rules without panels: core/iron_document/tests/narrative.rs.
import { createRequire } from 'node:module';
const { chromium } = createRequire(import.meta.url)('playwright-core');
declare const __iron: any, __narrative: any, __dock: any;
const BASE = process.env.IRON_URL || process.env.BASE || 'http://localhost:5185/Ironfell/', wrong: string[] = [];
const b = await chromium.launch({ executablePath: process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: 1680, height: 1000 } }); p.on('pageerror', (e: Error) => wrong.push(`page error: ${e.message}`));
await p.goto(BASE + '?demo&layout=default'); await p.waitForFunction(() => (globalThis as any).__documentOpened);
const run = async (c: string) => { const r = await p.evaluate((c: string) => __iron.code.run(c), c); if (!r.ok) throw Error(JSON.stringify(r).slice(0, 900)); return r.returned; };
const command = (c: object) => p.evaluate((c: object) => __iron.command(c), c), rest = (ms: number) => p.waitForTimeout(ms);
const same = (is: unknown, should: unknown, what: string) => { const [a, z] = [JSON.stringify(is), JSON.stringify(should)]; console.log(`${a === z ? 'ok  ' : 'FAIL'} ${what}${a === z ? '' : `: ${a}, not ${z}`}`); if (a !== z) wrong.push(what); };

const made = await run(`const tx = await iron.tx(), page = tx.createComposition('Tank'), pitch = tx.createParam(page, 'pitch', 2), gap = tx.createParam(page, 'gap', 4), word = tx.createParam(page, 'depth', 0);
tx.createNode(page, 'rect', { name: 'bar', x: 0, y: 0, width: 60, height: 60, fill: '#4e79a7' });
tx.createNarrative('one', ${JSON.stringify('::view{show=Tank}\n\n:go[First :go[a]{gap=5}, :go[b]{gap=6}, :go[c]{gap=7}.]{pitch=8}\n\n:go[Then more.]{pitch=9}\n\nA quiet line.')});
tx.createNarrative('two', ${JSON.stringify('::view{show=Tank}\n\n:go[Depth.]{depth=3} It is :go[now :val{depth} deep]{depth=4}. :go[Go on.]{gap=1}:go[Go on.]{gap=1}\n\nA quiet line.')});
await tx.commit('Two texts'); const i = await iron.index(); return Object.fromEntries(['pitch', 'gap', 'depth'].map((n) => [n, i.params.find((x) => x.name === n && x.composition === page.id)?.id ?? i.params.filter((x) => x.name === n).at(-1).id]));`);
const now = async () => { const r = await command({ op: 'leaf_json', nodes: Object.values(made), leaf: 'let.value' }) as Record<string, number>; return Object.fromEntries(Object.entries(made).map(([k, id]) => [k, +Number(r[id as string]).toFixed(3)])); };
const open = async (name: string, beside?: string) => { await p.evaluate(([name, beside]: any) => { __dock.addPanel({ id: `text ${name}`, component: 'view', title: name, params: { spec: { source: name, notation: 'narrative' } }, position: beside ? { referencePanel: beside, direction: 'below' } : undefined }).api.setActive(); }, [name, beside]); await p.waitForFunction((n: string) => __narrative.get(`text ${n}`)?.steps().of, name); };
const editor = <T>(name: string, f: (e: any, x: any) => T, x?: unknown) => p.evaluate(([n, f, x]: any) => (0, eval)(`(${f})`)(__narrative.get(`text ${n}`).editor(), x), [name, f.toString(), x] as any) as Promise<T>;
const steps = (name: string) => p.evaluate((n: string) => __narrative.get(`text ${n}`).steps(), name), said = async (name: string) => (await run(`return (await iron.narrative(${JSON.stringify(name)})).markdown;`)).trim();
const close = (name: string) => p.evaluate((n: string) => { const x = __dock.panels.find((x: any) => x.id === `text ${n}`); x.api.close(); }, name);

// The page has no view yet. The first step opens one, beside the text.
await p.evaluate(() => { for (const x of [...__dock.panels]) if (x.id !== 'timeline' && ['composition', 'narrative'].includes(x.params?.spec?.notation)) x.api.close(); });
await open('one'); await editor('one', (e) => e.stand(0, 1)); await rest(300);
same(await p.evaluate(() => [__dock.panels.find((x: any) => x.id === 'text one').api.isVisible, __dock.panels.some((x: any) => x.title === 'Tank' && x.api.isVisible), __dock.panels.find((x: any) => x.id === 'timeline').api.isVisible]), [true, true, true], 'a page that a step shows covers neither the text nor the timeline');

// Before the first step a hand can try things.
await editor('one', (e) => e.stand(0, 0)); await run(`const tx = await iron.tx(); tx.setParam('${made.pitch}', 7); await tx.commit('try');`);
same((await now()).pitch, 7, 'what is written at the beginning of a step is seen');
await run(`const tx = await iron.tx(); tx.setParam('${made.pitch}', 2); await tx.commit('as it was');`);

// The beginning of a step is the end of the one before, in the text and on the timeline.
await editor('one', (e) => e.stand(3, 0)); same(await editor('one', (e) => [e.here, e.far.to]), [2, 1], 'the beginning of a step is the end of the one before');

// Two texts: closing one leaves the other.
await open('two', 'text one'); await editor('two', (e) => e.stand(0, 1)); same((await now()).depth, 3, 'the text read last has the page');
await close('one'); await rest(200); same((await now()).depth, 3, 'closing another text leaves it');

// Someone writes a step before the one that is read.
await run(`const n = await iron.narrative('two'); const tx = await iron.tx(); tx.setNarrative('two', n.markdown.replace(':go[Depth.]', ':go[Before.]{gap=2} :go[Depth.]')); await tx.commit('a step before');`).catch((e) => wrong.push(String(e)));
await rest(600); const after = await steps('two'), there = await editor('two', (e) => e.steps[e.here]?.words);
same([after.of, there, await now()], [5, 'Depth.', { pitch: 2, gap: 2, depth: 3 }], 'the page has what the edited text says, and the reader stays at the words they were at');

// Typing elsewhere leaves the steps as they are: with a value in one, and two that say the same.
const before = await said('two'); await editor('two', (e) => { const v = e.view; v.dispatch(v.state.tr.insertText(' Really.', v.state.doc.content.size - 1)); return e.flush(); });
same(await said('two'), before + ' Really.', 'typing elsewhere leaves every step as it was');
// A copy of a paragraph says the same as the paragraph.
const n0 = (await steps('two')).of; await editor('two', (e) => { const v = e.view, S = v.state.selection.constructor; let from = 0, size = 0; v.state.doc.forEach((n: any, at: number) => { if (!size && n.type.name === 'paragraph') { from = at; size = n.nodeSize; } });
  v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, from + 1, from + size - 1))); const html = v.serializeForClipboard(v.state.selection.content()).dom.innerHTML; v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, v.state.doc.content.size - 1))); v.pasteHTML(html); return e.flush(); });
await rest(300); const pasted = (await said('two')).split('\n\n'); same([(await steps('two')).of, pasted.at(-1)], [2 * n0, 'A quiet line. Really.' + pasted[1]], 'a step that is copied keeps what it changes');
await close('two');

// The end of an outer step's block is pulled: that one is changed, and none in it.
await open('one'); await rest(200); const at = await editor('one', (e) => e.changes.findIndex((c: any) => c.what === 'pitch' && c.to === '8'));
const block = p.locator('[data-steps-timeline] .block').filter({ hasText: /^8/ }).first(), r = (await block.boundingBox())!, w = (r.width + 4) / 3;
await p.mouse.move(r.x + r.width - 3, r.y + r.height / 2); await p.mouse.down(); await p.mouse.move(r.x + r.width + w / 2, r.y + r.height / 2, { steps: 4 }); await p.mouse.up(); await rest(500);
same((await editor('one', (e) => e.changes.filter((c: any) => c.end > c.start).map((c: any) => [c.what, c.to, c.start, c.end]))), [['pitch', '8', 0, 4], ['gap', '5', 0, 1], ['gap', '6', 1, 2], ['gap', '7', 2, 3], ['pitch', '9', 3, 4]], `the end of an outer step's block moves that step's (${at})`);

// The panel is closed while a paragraph plays.
await editor('one', (e) => e.stand(-1, 1)); const ruler = (await p.locator('[data-steps-timeline] .ruler').boundingBox())!; await p.mouse.move(ruler.x + 5, ruler.y + 10); await p.keyboard.press('ArrowDown'); await rest(1300);
const during = await now(); await close('one'); await rest(200); const closed = await now(); await rest(2500);
same([during.gap !== 4, closed, await now()], [true, { pitch: 2, gap: 4, depth: 0 }, { pitch: 2, gap: 4, depth: 0 }], 'a text that is closed while it plays lets go of the page for good');

// What is done with the keys inside a step stays in it: a value put in, code over all of it, and two paragraphs made one.
const text = async (name: string, md: string) => { await run(`const tx = await iron.tx(); tx.createNarrative(${JSON.stringify(name)}, ${JSON.stringify('::view{show=Tank}\n\n' + md)}); await tx.commit('a text');`); await open(name); await rest(150); };
const type = (name: string, f: (v: any, e: any, S: any) => void) => p.evaluate(([n, f]: any) => { const e = __narrative.get(`text ${n}`).editor(), v = e.view; (0, eval)(`(${f})`)(v, e, v.state.selection.constructor); return e.flush(); }, [name, f.toString()] as any);
const body = async (name: string) => (await said(name)).split('\n\n').slice(1).join(' | ');
await text('three', ':go[Depth.]{depth=3}\n\n:go[One]{pitch=3}\n\n:go[Two]{pitch=3}');
const depth = `#${(made.depth as string).replace('#', '')}.let.value`;
await p.evaluate((d: string) => { const e = __narrative.get('text three').editor(), v = e.view, S = v.state.selection.constructor; let at = 0; v.state.doc.descendants((n: any, pos: number) => { if (n.isText && n.text === 'Depth.') at = pos; }); v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, at + 2))); e.insertValue(d, null, null); return e.flush(); }, depth); await rest(200);
same((await body('three')).split(' | ')[0], ':go[De:val{depth}pth.]{depth=3}', 'a value put into a step is in it');
await type('three', (v, e, S) => { let at = 0; v.state.doc.descendants((n: any, pos: number) => { if (n.isText && n.text === 'One') at = pos; }); v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, at, at + 3))); e.toggle('code'); });
same((await body('three')).split(' | ')[1], ':go[`One`]{pitch=3}', 'a step whose words are code is a step');
await type('three', (v) => { let at = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent === 'Two') at = pos; }); v.dispatch(v.state.tr.join(at)); });
same((await body('three')).split(' | ')[1], ':go[`One`]{pitch=3}:go[Two]{pitch=3}', 'two paragraphs made one keep both steps'); await close('three');

// A block is pulled before the store has heard of what was typed.
await text('four', ':go[A]{gap=1}\n\n:go[B]{gap=2}\n\n:go[C]{gap=3}\n\n:go[D]{gap=5}');
await editor('four', (e) => { const v = e.view, [b, c] = [e.steps[1].id, e.steps[2].id]; let at = 0, size = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent === 'A') { at = pos; size = n.nodeSize; } }); v.dispatch(v.state.tr.delete(at, at + size)); e.until(b, c); return e.flush(); }); await rest(200);
same(await body('four'), ':go[B]{gap=2 until=c} | :go[C]{gap=3 as=c} | :go[D]{gap=5}', 'a block that is pulled while the text is typed in is the one that changes');
// A view block takes the reader to where it stands.
await editor('four', (e) => e.stand(1, 1)); await rest(100); const later = (await now()).gap; await p.locator('.nb-view-header:visible').first().click(); await rest(300);
same([later, (await now()).gap], [3, 4], 'a press on a view block goes back to it'); await close('four');

// A paragraph plays, and someone reads another text: the page is theirs.
await open('one'); await editor('one', (e) => e.stand(-1, 1)); await rest(100); { const r = (await p.locator('[data-steps-timeline] .ruler').boundingBox())!; await p.mouse.move(r.x + 5, r.y + 10); await p.keyboard.press('ArrowDown'); } await rest(500);
await open('two', 'text one'); await editor('two', (e) => e.stand(0, 1)); const theirs = await now(); await rest(2500); same(await now(), theirs, 'a paragraph that plays stops when another text is read'); await close('one');
// A second panel with the same text, closed; the text called something else, and closed; the text deleted.
await p.evaluate(() => { __dock.addPanel({ id: 'text again', component: 'view', title: 'again', params: { spec: { source: 'two', notation: 'narrative' } } }).api.setActive(); }); await p.waitForFunction(() => __narrative.get('text again')?.steps().of);
await close('again'); await rest(200); same(await now(), theirs, 'a second panel with the same text is closed, and the reader stays');
await run(`const i = await iron.index(), tx = await iron.tx(); tx.set(i.narratives.find((n) => n.name === 'two').id, { name: 'zwei' }); await tx.commit('another name');`); await close('two'); await rest(200);
same(await now(), { pitch: 2, gap: 4, depth: 0 }, 'a text with another name lets go of the page like any');
await text('five', ':go[A]{gap=1} :go[B]{gap=2}'); await editor('five', (e) => e.stand(1, 1)); await run(`const i = await iron.index(), tx = await iron.tx(); tx.delete(i.narratives.find((n) => n.name === 'five').id); await tx.commit('gone');`); await rest(400);
same([await now(), await editor('five', (e) => [e.here, e.steps.length]), await p.locator('[data-steps-timeline]').count()], [{ pitch: 2, gap: 4, depth: 0 }, [-1, 0], 0], 'a text that is deleted lets go of the page and of the timeline'); await close('five');

same((await run(`const tx = await iron.tx(); const r = await tx.preview({ shots: [{ source: 'Tank', narrative: 'one', step: 5 }] }); return r.shots[0].errors;`)), ['the narrative has no step 5'], 'a picture of a step that is not there is an error');
await b.close(); console.log(wrong.length ? `FAIL ${wrong.join('; ')}` : 'PASS steps'); process.exit(wrong.length ? 1 : 0);
