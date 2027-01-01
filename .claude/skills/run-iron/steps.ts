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
const steps = (name: string) => p.evaluate((n: string) => __narrative.get(`text ${n}`).steps(), name), said = async (name: string) => (await command({ op: 'narrative_markdown', source: name, ids: false }) as any).markdown.trim() as string;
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
// A copy of a paragraph is words for the same steps.
const n0 = (await steps('two')).of; await editor('two', (e) => { const v = e.view, S = v.state.selection.constructor; let from = 0, size = 0; v.state.doc.forEach((n: any, at: number) => { if (!size && n.type.name === 'paragraph') { from = at; size = n.nodeSize; } });
  v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, from + 1, from + size - 1))); const html = v.serializeForClipboard(v.state.selection.content()).dom.innerHTML; v.dispatch(v.state.tr.setSelection(S.create(v.state.doc, v.state.doc.content.size - 1))); v.pasteHTML(html); return e.flush(); });
await rest(300); const pasted = (await said('two')).split('\n\n'); same([(await steps('two')).of, pasted.at(-1)!.startsWith('A quiet line. Really.:go[Before.]{s'), await editor('two', (e) => e.parts()[0].length)], [n0, true, 2], 'words that are copied tell the same steps');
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
await editor('four', (e) => { const v = e.view, [b, c] = [e.steps[1].id, e.steps[2].id]; let at = 0, size = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent === 'A') { at = pos; size = n.nodeSize; } }); v.dispatch(v.state.tr.delete(at, at + size)); return e.until(e.changes.find((x: any) => x.step === b).id, c); }); await rest(200);
same(await body('four'), '::step{gap=1} | :go[B]{gap=2 over=s4} | :go[C]{gap=3 as=s4} | :go[D]{gap=5}', 'a block that is pulled while the text is typed in is the one that changes');
// The words of A went, and it happens still: it stands as a dot, and in the text on a line of its own.
same(await editor('four', (e) => [e.steps.length, e.view.dom.querySelectorAll('.nb-quiet').length]), [4, 1], 'a step whose words were deleted is there without words');
// It goes along with what is typed before it, and Backspace behind it deletes it, as a letter.
{
  const dot = (e: any) => e.view.posAtDOM(e.view.dom.querySelector('.nb-quiet'), 0);
  await text('dots', ':go[A]{gap=1}\n\n::step{gap=2}\n\n:go[B]{gap=3}');
  const at = await editor('dots', dot); await type('dots', (v) => { let to = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent === 'A') to = pos + 1; }); v.dispatch(v.state.tr.insertText('Well: ', to)); });
  same(await editor('dots', dot), at + 6, 'a dot goes along with the words before it'); await close('dots');
  await editor('four', (e) => { const v = e.view, at = v.posAtDOM(v.dom.querySelector('.nb-quiet'), 0); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at)))); v.focus(); });
  const all = await body('four'); await p.keyboard.type('x'); await p.keyboard.press('Backspace'); await rest(700);
  same(await body('four'), all, 'a letter typed behind a dot is what Backspace takes first');
  await p.keyboard.press('Backspace'); await rest(500);
  same([await editor('four', (e) => [e.steps.length, e.view.dom.querySelectorAll('.nb-quiet').length]), (await body('four')).includes('::step')], [[3, 0], false], 'Backspace behind a dot deletes its step');
  await p.keyboard.press('Meta+z'); await rest(500); same((await body('four')).includes('::step{gap=1}'), true, 'and undo brings it back');
  const behind = (name: string, where: string) => editor(name, (e, where) => { const v = e.view, at = v.posAtDOM(v.dom.querySelector(where), 0); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at)))); v.focus(); }, where);
  await behind('four', '.nb-quiet'); await p.keyboard.press('Enter'); await p.keyboard.press('Backspace'); await rest(700);
  same(await body('four'), all, 'Enter behind a dot and Backspace leave all as it was');
  // A short text on the same steps: what the first has words for is not deleted from here.
  const c = await editor('four', (e) => e.steps[2].id); await run(`const tx = await iron.tx(); tx.createNarrative('four short', 'In short :go[C]{${c}} it is.'); await tx.commit('short');`); await open('four short', 'text four'); await rest(150);
  await behind('four short', '.nb-go .nb-quiet, .nb-go + .nb-quiet'); await p.keyboard.press('Backspace'); await rest(700);
  same([await editor('four short', (e) => e.steps.length), await editor('four', (e) => e.steps.length), await body('four')], [4, 4, all], 'Backspace in a second text deletes no step that the first has words for'); await close('four short');
}
// A view block takes the reader to where it stands.
await editor('four', (e) => e.stand(2, 1)); await rest(100); const later = (await now()).gap; await p.locator('.nb-view-header:visible').first().click(); await rest(300);
same([later, (await now()).gap], [3, 4], 'a press on a view block goes back to it');
// Without the block its page is still turned to: a ring says so.
await editor('four', (e) => { const v = e.view; let to = 0, from = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.type.name === 'view') { from = pos; to = pos + n.nodeSize; } }); v.dispatch(v.state.tr.delete(from, to)); }); await rest(900);
same(await editor('four', (e) => [...e.view.dom.querySelectorAll('.nb-turn')].map((d: any) => d.title)), ['Shows Tank from here on. Backspace deletes it'], 'a page whose block is gone is there as a ring'); await close('four');

// Words typed at the end of a caption, with a step without words behind the page: Backspace takes a letter, also after a pause.
await text('caption', ':go[A]{gap=1}'); await run(`const n = await iron.narrative('caption'); const tx = await iron.tx(); tx.setNarrative(n.id, n.markdown.replace(/::view.*/, (v) => v.replace('::view', '::view[Look]') + '\\n\\n::step{pitch=4}')); await tx.commit('a dot');`); await rest(500);
await editor('caption', (e) => { const v = e.view; let at = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.type.name === 'view') at = pos + n.nodeSize - 1; }); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at), -1))); v.focus(); });
await p.keyboard.type(' abx'); await rest(900); await p.keyboard.press('Backspace'); await rest(700);
same((await said('caption')).split('\n\n').slice(0, 2), ['::view[Look ab]{show=Tank}', '::step{pitch=4}'], 'Backspace in a caption takes a letter, also after a pause'); await close('caption');

// A letter before the first words, with a step before them, and before the first words in a step.
await text('before', '::step{pitch=4}\n\n:go[Go]{gap=1}\n\nSo :go[:step{pitch=5} on]{gap=2}'); const four = await editor('before', (e) => e.steps.length);
for (const word of ['Go', 'So  on']) {
  await editor('before', (e, word) => { const v = e.view; let at = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent.trim() === word) at = pos + 1 + (word === 'Go' ? 0 : 3); }); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at)))); v.focus(); }, word);
  const all = await said('before'); await p.keyboard.type('x'); await rest(900); await p.keyboard.press('Backspace'); await rest(700);
  same([await said('before'), await editor('before', (e) => e.steps.length)], [all, four], `a letter before “${word}” is what Backspace takes, also after a pause`);
}
// The same with a page whose block is gone, before the first words.
await editor('before', (e) => { const v = e.view; let to = 0, from = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.type.name === 'view') { from = pos; to = pos + n.nodeSize; } }); v.dispatch(v.state.tr.delete(from, to)); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(1)))); v.focus(); }); await rest(900);
await p.keyboard.type('Now x'); await rest(900); await p.keyboard.press('Backspace'); await rest(700);
same([(await said('before')).includes('Now :go[Go]'), (await said('before')).startsWith('::step{show=Tank}'), await editor('before', (e) => e.steps.length)], [true, true, four], 'a letter before the first words, behind a page without a block, is what Backspace takes');
// A line that was made before the first words goes first too; then the step.
{
  const front = await said('before'); await editor('before', (e) => { const v = e.view; let at = 0; v.state.doc.forEach((n: any, pos: number) => { if (n.textContent === 'Now Go') at = pos + 5; }); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at)))); v.focus(); });
  await p.keyboard.press('Enter'); await rest(900); await p.keyboard.press('Backspace'); await rest(700); same(await said('before'), front, 'a line made before the first words is what Backspace takes, also after a pause');
  await editor('before', (e) => { const v = e.view; v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(1)))); });
  await p.keyboard.press('Enter'); await rest(900); await p.keyboard.press('Backspace'); await rest(700); same(await said('before'), front, 'and one that is empty');
}
// Who goes to the dot in front of the words in a step, and types nothing, deletes that.
await editor('before', (e) => { const v = e.view, dots = [...v.dom.querySelectorAll('.nb-quiet')], at = v.posAtDOM(dots.at(-1), 0); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.near(v.state.doc.resolve(at)))); v.focus(); });
await p.keyboard.press('Backspace'); await rest(700); same([(await said('before')).includes('So :go[ on]'), (await said('before')).includes('pitch=5')], [true, false], 'Backspace behind a dot before the words in a step deletes it, and no letter');
await close('before');

// A view and a step from another document are words here.
await text('pasted', ':go[Words.]{gap=1}');
await editor('pasted', (e) => { const v = e.view; v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.atEnd(v.state.doc))); v.pasteHTML('<p>And <span class="nb-mention" data-target="#1" data-doc="other">it</span></p><div class="nb-view" data-view=\'{"step":"#1","show":"#2","focus":"","doc":"other"}\'>Imported <span data-go=\'{"target":"#1","doc":"other"}\'>words</span></div>'); return e.flush(); });
same(await body('pasted'), ':go[Words.]{gap=1}And it | Imported words', 'what is pasted from another document is words'); await close('pasted');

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

// What a hand changes where the text has set any of it is tried, whole, and not saved; undo goes by what was done last.
const bar = await run(`const i = await iron.index(), tx = await iron.tx(), page = i.compositions.find((c) => c.name === 'Tank').id; const r = tx.createNode(page, 'rect', { name: 'block', x: 0, y: 200, width: 60, height: 60, fill: '#4e79a7' }); await tx.commit('a block'); return r.id;`) as string;
await text('six', ':go[Right.]{block.x=100}\n\n:go[Later.]{time=3}\n\nWords.'); await editor('six', (e) => e.stand(0, 1)); await rest(300);
const place = async () => { const of = async (leaf: string) => Math.round(((await command({ op: 'leaf_json', nodes: [bar], leaf })) as any)[bar]); return [await of('transform2d.x'), await of('transform2d.y'), ((await command({ op: 'version' })) as any).version - v0]; };
let v0 = 0; v0 = (await place())[2]; const canvas = async () => { const id = await p.evaluate(() => { const x = __dock.panels.find((x: any) => x.title === 'Tank'); x.api.setActive(); return x.id; }); await rest(300); return p.evaluate((id: string) => { const r = __dock.panels.find((x: any) => x.id === id).view.content.element.getBoundingClientRect(); return [r.x, r.y]; }, id); };
same(await place(), [100, 200, 0], 'where the text has it');
await command({ op: 'inspect_patch', node: bar, patch: JSON.stringify({ values: { 'transform2d.x': '30' } }) }); same(await place(), [30, 200, 0], 'a number that is typed is tried, and seen');
const [cx, cy] = await canvas(), grip = [cx + 60, cy + 230]; await p.mouse.move(grip[0], grip[1]); await rest(100); await p.mouse.down(); await p.mouse.move(grip[0] + 40, grip[1] + 40, { steps: 6 }); await p.mouse.up(); await rest(200);
const dragged = await place(); same([dragged[0] !== 30, dragged[1] !== 200, dragged[2]], [true, true, 0], 'a drag to the side and down is tried whole');
await p.keyboard.press('Meta+z'); await rest(200); same(await place(), [30, 200, 0], 'undo takes back the drag, all of it'); await p.keyboard.press('Meta+z'); await rest(200); same(await place(), [100, 200, 0], 'and then the number');
// Words that were typed before a try are saved before it, however soon it comes.
await editor('six', (e) => { const v = e.view; v.focus(); v.dispatch(v.state.tr.insertText(' More.', v.state.doc.content.size - 1)); }); await p.mouse.move(cx + 120, cy + 230); await p.mouse.down(); await p.mouse.move(cx + 150, cy + 230, { steps: 4 }); await p.mouse.up(); await rest(900);
const both = await place(); await p.keyboard.press('Meta+z'); await rest(300); same([both[0] !== 100, both[2], (await place())[0], (await said('six')).endsWith('Words. More.')], [true, 1, 100, true], 'undo takes back what was done last, not what was saved last');
// The time.
await editor('six', (e) => e.stand(1, 1)); await rest(100); const clock = async () => { const c = await command({ op: 'clock_read' }) as any; return [+c.t.toFixed(2), c.playing]; };
const t3 = await clock(); await command({ op: 'clock_set', fields: JSON.stringify({ t: 1 }) }); const t1 = await clock(); await close('six'); await rest(200); same([t3, t1, await clock()], [[3, false], [1, false], [0, false]], 'the ruler is tried too, and the page has its own time again after');

// A block is typed, sent, and typed in again before the answer; then the panel is closed at once.
await text('seven', ':go[One.]{gap=1}'); await editor('seven', (e) => { const v = e.view, end = () => v.state.doc.content.size - 1; v.dispatch(v.state.tr.split(end())); v.dispatch(v.state.tr.insertText('Two', end())); void e.flush(); v.dispatch(v.state.tr.insertText(' and more', end())); });
await close('seven'); await rest(700); same(await body('seven'), ':go[One.]{gap=1} | Two and more', 'the last words are saved, once, when a text is closed');

same((await run(`const tx = await iron.tx(); const r = await tx.preview({ shots: [{ source: 'Tank', narrative: 'one', step: 5 }] }); return r.shots[0].errors;`)), ['the narrative has no step 5'], 'a picture of a step that is not there is an error');
// Another document is opened in the same tab: what was copied in the first is words there.
{
  const q = await (await b.newContext({ viewport: { width: 1400, height: 900 } })).newPage(); await q.goto(BASE + '?new=empty&layout=default'); await q.waitForFunction(() => (globalThis as any).__documentOpened && __iron.scopes);
  const write = (words: string) => q.evaluate(async (words: string) => {
    await __iron.scopes.create('empty');
    const r = await __iron.code.run(`const tx = await iron.tx(), page = tx.createComposition('P'); const k = tx.createParam(page, 'k', 1); tx.createNarrative('t', ${JSON.stringify('::view{show=P}\n\n')} + ${JSON.stringify(words)}); return (await tx.commit('t')).ok;`);
    __dock.addPanel({ id: 'words', component: 'view', title: 't', params: { spec: { source: 't', notation: 'narrative' } } }).api.setActive();
    return r;
  }, words);
  const ready = () => q.waitForFunction(() => __narrative.get('words')?.editor()?.steps.length), text = () => q.evaluate(async () => (await __iron.command({ op: 'narrative_markdown', source: 't', ids: false })).markdown);
  await write(':go[Go]{k=2} :e[it]{k} is :val{k}.'); await ready();
  const copied = await q.evaluate(() => { const v = __narrative.get('words').editor().view; v.focus(); v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.between(v.state.doc.resolve(3), v.state.doc.resolve(v.state.doc.content.size - 1)))); const d = new DataTransfer(); v.dom.dispatchEvent(new ClipboardEvent('copy', { clipboardData: d, bubbles: true, cancelable: true })); return d.getData('text/html') || v.serializeForClipboard(v.state.selection.content()).dom.innerHTML; });
  await write(':go[Else]{k=3}'); await ready();
  await q.evaluate((html: string) => { const e = __narrative.get('words').editor(), v = e.view; v.dispatch(v.state.tr.setSelection(v.state.selection.constructor.atEnd(v.state.doc))); v.pasteHTML(html); return e.flush(); }, copied);
  same([copied.includes('data-go'), (await text()).trim().split('\n\n').slice(1).join(' | ').replace(/ is .*/, '')], [true, ':go[Else]{k=3}Go it'], 'what was copied in one document is words in the next that is opened in the tab');
}
// A page that one program draws out of many params of its own is spoken of, and one put together from parts is not.
const wanted = (grouped: boolean) => run(`const tx = await iron.tx(), page = tx.createComposition('All ${grouped}'), names = ['a', 'b', 'c', 'd', 'e', 'f'];
const draw = (at, name, of) => tx.createCodeModel(at, { name, inputs: Object.fromEntries(of.map((n) => [n, tx.createParam(page, n, 9)])), source: 'defineModel((i, ui) => ({ scene: Object.keys(i).map((k) => ui.circle({ key: k, cx: 20, cy: 20, r: () => i[k]() })) }))' });
if (${grouped}) for (const n of names) draw(tx.createNode(page, 'group', { name: 'thing ' + n, width: 40, height: 40 }), n + ' drawing', [n]); else draw(page, 'all of it', names);
return ((await tx.commit('a page')).parts ?? []).map((x) => x.split(',')[0]);`);
same([await wanted(false), await wanted(true)], [['all of it draws its page as one program'], []], 'a page that is one program is told to be made of parts');

await b.close(); console.log(wrong.length ? `FAIL ${wrong.join('; ')}` : 'PASS steps'); process.exit(wrong.length ? 1 : 0);
