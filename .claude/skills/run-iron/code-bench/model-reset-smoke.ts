import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const host = await PageHost.launch({ size: '1200x800@1' });
try {
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0', 'window.__iron?.code');
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined);
  assert.deepEqual(host.errors.filter(error => error.includes('Engine message failed theme')), []);
  const run = async (script: string) => {
    const result = await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`) as any;
    assert.ok(result.ok, JSON.stringify(result));
    return result.returned;
  };
  const model = await run(`
    const page = (await iron.index()).compositions.find(comp => comp.dims === '2d');
    const tx = await iron.tx(), flag = tx.createParam(page.id, 'flag', 1);
    const model = tx.createCodeModel(page.id, { name: 'sticky', inputs: {flag}, source:
      'defineModel({ state: { seen: false }, run(inputs, ui, state) { state.seen ||= inputs.flag === 1; return {data: {seen: state.seen, flag: inputs.flag}, scene: []} } })' });
    const created = await tx.commit('create sticky model');
    if (!created.ok) throw Error(JSON.stringify(created));
    const edit = await iron.tx();
    edit.setParam(flag.id, 0);
    const edited = await edit.commit('turn flag off');
    if (!edited.ok) throw Error(JSON.stringify(edited));
    return {id: model.id, seen: (await iron.get(model.id)).data.seen};`);
  assert.equal(model.seen, true);
  const read = `const id = ${JSON.stringify(model.id)}; return (await iron.get(id)).data;`;
  assert.deepEqual(await run(read), {flag: 0, seen: true});
  const before = await host.eval(`return (await __iron.command({ op: 'settled', nodes: [${JSON.stringify(model.id)}] })).seq`);
  await host.eval('const app = window.__iron; await app.load(await app.save()); return true');
  const deadline = Date.now() + 5000;
  for (;;) {
    const result = await host.eval(`return await __iron.command({ op: 'settled', nodes: [${JSON.stringify(model.id)}] })`) as any;
    if (result.done && result.models.length === 1 && result.models[0].published > Number(before)) break;
    assert.ok(Date.now() < deadline, JSON.stringify([result,host.errors,host.logs.slice(-5)]));
    await host.page.waitForTimeout(30);
  }
  assert.equal((await run(read)).seen, false, 'a replacement document inherited mutable model state');
  console.log('PASS: state survives edits but not document replacement');
} finally {
  await host.close();
}
