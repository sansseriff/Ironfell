import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const host = await PageHost.launch();
try {
  await host.page.route('http://127.0.0.1:4318/**', route => route.fulfill({ json: {} }));
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0', 'window.__iron?.code');
  await host.page.waitForFunction('window.__documentOpened !== undefined');
  const result = await host.eval(`
    const api = __iron, identity = () => api.command({op:'version'});
    const a = await identity();
    let release, started;
    globalThis.holdEdit = new Promise(r => release = r);
    const ready = new Promise(r => started = r);
    globalThis.editStarted = started;
    const delayed = api.code.run("const tx = await iron.tx(); tx.createComposition('Wrong', '2d'); editStarted(); await holdEdit; return tx.commit()");
    await Promise.race([ready, delayed.then(r => { throw Error(JSON.stringify(r)) })]);
    await api.scopes.create('empty','B');
    const b = await identity();
    release();
    const edit = await delayed;
    const after = await identity();
    await api.scopes.open(a.scope);
    const again = await identity();
    const snapshot = await api.save();
    await api.load(snapshot);
    let reloaded = await identity();
    for (let i = 0; i < 100 && reloaded.instance === again.instance; ++i) {
      await new Promise(requestAnimationFrame);
      reloaded = await identity();
    }
    const rejected = await Promise.all([
      api.command({op:'apply', instance:again.instance, transaction_json:'{}', expect_version:a.version}),
      api.command({op:'tx_apply', instance:again.instance, request:{label:'stale', intents:[], expect_version:null}})
    ]);
    return {a,b,after,again,reloaded,edit,rejected};
  `) as any;
  assert.ok(result.a.scope);
  assert.notEqual(result.a.scope, result.b.scope);
  assert.equal(result.a.version, result.b.version);
  assert.deepEqual(result.after, result.b);
  assert.ok(!result.edit.ok || result.edit.returned?.ok === false);
  assert.equal(result.again.scope, result.a.scope);
  assert.equal(result.again.version, result.a.version);
  assert.notEqual(result.again.instance, result.a.instance);
  assert.equal(result.reloaded.scope, result.again.scope);
  assert.equal(result.reloaded.version, result.again.version);
  assert.notEqual(result.reloaded.instance, result.again.instance);
  for (const reply of result.rejected) assert.equal(reply.errors[0].kind, 'replaced');
  const detached = await host.eval(`
    const api = __iron, a = api.scope().current.id;
    await api.scopes.create('empty', 'C');
    const c = api.scope().current.id;
    await api.scopes.create('empty', 'Visible');
    const before = await api.command({op:'version'});
    const write = (id, name) => api.runInDocument(id, "const tx = await iron.tx(); tx.createComposition('" + name + "', '2d'); return tx.commit()");
    const runs = await Promise.all([write(a, 'First'), write(c, 'Second')]);
    const after = await api.command({op:'version'});
    const names = async id => {
      await api.scopes.open(id);
      return (await api.code.index()).compositions.map(p => p.name);
    };
    return {runs, before, after, first:await names(a), second:await names(c)};
  `) as any;
  for (const run of detached.runs) assert.ok(run.ok && run.returned.ok, JSON.stringify(run));
  assert.deepEqual(detached.before, detached.after);
  assert.ok(detached.first.includes('First') && !detached.first.includes('Second'));
  assert.ok(detached.second.includes('Second') && !detached.second.includes('First'));
  assert.deepEqual(host.errors, []);
  console.log('PASS: two detached agents saved distinct documents while the editor stayed on a third');
  console.log('PASS: delayed SDK edit and both stale apply paths rejected across equal-version replacements');
} finally { await host.browser.close(); }
