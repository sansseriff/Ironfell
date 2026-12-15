import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const host = await PageHost.launch();

try {
  // The optional local agent is unrelated to document inspection.
  await host.page.route('http://127.0.0.1:4318/**', route => route.fulfill({ json: {} }));
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0', 'window.__iron?.code');
  await host.page.waitForFunction('window.__documentOpened !== undefined');
  const script = `
    if (!iron.describe('tx.preview').includes('shots') || !iron.describe('ui.mesh3d').includes('mesh3d(')) throw Error('SDK discovery mismatch');
    const page = (await iron.index()).compositions.find(c => c.name === 'main').id;
    const tx = await iron.tx();
    const a = tx.createParam(page, 'a', 3);
    const b = tx.createParam(page, 'b', 5);
    const model = tx.createCodeModel(page, { name: 'Two views', inputs: { a },
      source: 'function run(i, ui) { return {scene:[ui.rect({key:"lens/左",x:20,y:30,width:40,height:50}),ui.rect({key:"two",x:80,y:30,width:40,height:50})]} }' });
    const planned = await tx.plan();
    if (!planned.ok || !planned.operations || planned.aliases || (await iron.sceneItems()).length) throw Error(JSON.stringify(planned));
    const first = await tx.commit();
    if (!first.ok) throw Error(JSON.stringify(first));
    const copy = await iron.tx();
    const second = copy.createComposition('Second', '2d');
    const view = copy.createNode(second, 'group', {name:'Another view', 'transform2d.x':100,'transform2d.sx':2, 'repeat.each':{formula:"get("+model.id+".query.value, 'scene', list())"}, 'repeat.omit': {formula:"list('two')"}});
    copy.createNode(view, 'rect', {x:10,y:10,width:20,height:20});
    copy.set(model.id, {'query.input': {formula:'record(a: '+a.id+'.let.value, sum: '+a.id+'.let.value + '+b.id+'.let.value)'}});
    const result = await copy.commit();
    if (!result.ok) throw Error(JSON.stringify(result));
    const items = await iron.sceneItems(model.id);
    const scoped = await iron.query({type:'scene',in:second.id});
    const node = await iron.get(model.id);
    const explanation = await iron.explain(model.id);
    const one = await iron.get(scoped[0].id);
    const itemExplanation = await iron.explain(one.id);
    const hits = await iron.inRect(second.id, [100,0,200,100]);
    return {items, itemExplanation, scoped, explanation, one, hits, inputs:node.inputs, second:second.id, group:view.id, a:a.id, b:b.id, result};
  `;
  const result = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
  assert.ok(result.ok, result.error);
  const r = result.returned;
  assert.equal(r.items.length, 3, JSON.stringify(r));
  assert.equal(new Set(r.items.map((i: any) => i.id)).size, 3);
  assert.deepEqual(r.scoped.map((i: any) => [i.key, i.group, i.composition]), [['lens/左', r.group, r.second]]);
  assert.equal(r.one.id, r.scoped[0].id);
  assert.equal(r.itemExplanation.item.key, 'lens/左');
  assert.ok(r.one.bounds[0] >= 100, JSON.stringify(r.one));
  assert.deepEqual(r.one.models, [r.one.model]);
  assert.ok(r.hits.some((hit: any) => hit.sceneItem === r.one.id), JSON.stringify(r.hits));
  assert.equal(r.explanation.inputs[1].computed, true);
  assert.equal(r.explanation.inputs[1].id, null);
  assert.equal(r.inputs[0].source.id, r.a);
  assert.equal(r.inputs[1].source, undefined);
  assert.deepEqual(r.inputs[1].reads.map((d: any) => d.id).sort(), [r.a, r.b].sort());
  const leaf = r.hits.find((hit: any) => hit.sceneItem === r.one.id).id;
  const deletion = await host.eval(`
    await __iron.code.mark();
    const removed = await __iron.code.run("const t = await iron.tx(); t.delete('" + ${JSON.stringify(leaf)} + "'); return t.commit()");
    const before = await __iron.code.humanDelta();
    await __iron.code.mark();
    const undo = await __iron.code.run("return iron.undo()");
    const after = await __iron.code.humanDelta();
    return {removed, undo, before, after};
  `) as any;
  assert.ok(deletion.removed.returned?.ok, JSON.stringify(deletion));
  assert.ok(deletion.undo.returned?.ok, JSON.stringify(deletion));
  for (const [delta, restored] of [[deletion.before, false], [deletion.after, true]]) {
    assert.ok(delta.deletedItems.some((i: any) => i.group === r.group && i.key === 'lens/左' && i.restored === restored), JSON.stringify(deletion));
  }
  const [x, y, right, bottom] = r.one.bounds;
  const markScript = `const t = await iron.tx(); t.createNode('${r.second}', 'rect', {
    x:${x}, y:${y}, width:${right-x}, height:${bottom-y}
  }); return t.commit()`;
  const delta = await host.eval(`
    await __iron.code.mark();
    await __iron.code.run(${JSON.stringify(markScript)});
    return await __iron.code.humanDelta();
  `) as any;
  assert.equal(delta.annotations[0]?.target, 'lens/左', JSON.stringify(delta));
  const mixedScript = `
    const page = '${r.second}';
    const t = await iron.tx();
    const fallback = t.createCodeModel(page, { name: 'Fallback', inputs: {}, source: 'function run(){ return {scene:[]} }' });
    const created = await t.commit();
    if (!created.ok) throw Error(JSON.stringify(created));
    const next = await iron.tx();
    const group = next.createNode(page, 'group', {name:'Mixed', 'repeat.each':{formula:"get(${r.one.model}.query.value, 'scene', get("+fallback.id+".query.value, 'scene', list()))"}});
    next.createNode(group, 'rect', {x:350,y:150,width:20,height:20});
    const committed = await next.commit();
    if (!committed.ok) throw Error(JSON.stringify(committed));
    const items = await iron.query({type:'scene',in:group.id});
    const item = await iron.get(items[0].id);
    const explanation = await iron.explain(item.id);
    const hits = await iron.inRect(page, [300,100,400,200]);
    return {item, explanation, hits, fallback:fallback.id};
  `;
  const mixed = await host.eval(`return await __iron.code.run(${JSON.stringify(mixedScript)})`) as any;
  assert.ok(mixed.ok, JSON.stringify(mixed));
  const {item, explanation, hits, fallback} = mixed.returned;
  assert.equal(item.model, null);
  assert.deepEqual(item.models.sort(), [r.one.model, fallback].sort());
  assert.equal(explanation.owner, null);
  assert.deepEqual(explanation.models.sort(), item.models);
  assert.ok(hits.some((hit: any) => hit.sceneItem === item.id), JSON.stringify(hits));
  assert.deepEqual(host.errors, []);
  console.log('PASS: transformed views, Unicode deletion and undo, mixed-model ownership and hits');
} finally { await host.browser.close(); }
