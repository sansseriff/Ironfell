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
      source: 'function run(i, ui) { return {scene:[ui.rect({key:"one",x:20,y:30,width:40,height:50}),ui.rect({key:"two",x:80,y:30,width:40,height:50})]} }' });
    const first = await tx.commit();
    if (!first.ok) throw Error(JSON.stringify(first));
    const copy = await iron.tx();
    const second = copy.createComposition('Second', '2d');
    const view = copy.createNode(second, 'group', {name:'Another view', 'repeat.each':{formula:"get("+model.id+".query.value, 'scene', list())"}, 'repeat.omit': {formula:"list('two')"}});
    copy.createNode(view, 'rect', {x:10,y:10,width:20,height:20});
    copy.set(model.id, {'query.input': {formula:'record(a: '+a.id+'.let.value, sum: '+a.id+'.let.value + '+b.id+'.let.value)'}});
    const result = await copy.commit();
    if (!result.ok) throw Error(JSON.stringify(result));
    const items = await iron.sceneItems(model.id);
    const scoped = await iron.query({type:'scene',in:second.id});
    const node = await iron.get(model.id);
    const explanation = await iron.explain(model.id);
    const one = await iron.get(scoped[0].id);
    const hits = await iron.inRect(second.id, [0,0,100,100]);
    return {items, scoped, explanation, one, hits, inputs:node.inputs, second:second.id, group:view.id, a:a.id, b:b.id, result};
  `;
  const result = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
  assert.ok(result.ok, result.error);
  const r = result.returned;
  assert.equal(r.items.length, 3, JSON.stringify(r));
  assert.equal(new Set(r.items.map((i: any) => i.id)).size, 3);
  assert.deepEqual(r.scoped.map((i: any) => [i.key, i.group, i.composition]), [['one', r.group, r.second]]);
  assert.equal(r.one.id, r.scoped[0].id);
  assert.ok(r.hits.some((hit: any) => hit.sceneItem === r.one.id), JSON.stringify(r.hits));
  assert.equal(r.explanation.inputs[1].computed, true);
  assert.equal(r.explanation.inputs[1].id, null);
  assert.equal(r.inputs[0].source.id, r.a);
  assert.equal(r.inputs[1].source, undefined);
  assert.deepEqual(r.inputs[1].reads.map((d: any) => d.id).sort(), [r.a, r.b].sort());
  assert.deepEqual(host.errors, []);
  console.log('PASS: two views, independent omission, concrete item IDs and computed dependencies');
} finally { await host.browser.close(); }
