import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const writer = await PageHost.launch();
const reader = await PageHost.launch();
try {
  for (const host of [writer, reader]) {
    await host.goto(url, 'window.__iron?.code');
    await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
    host.takeLogs();
  }
  const local = await reader.eval('return __iron.scope().current.id');
  const original = await reader.eval('return await __iron.save()');
  const created = await writer.eval(`return await __iron.code.run(\`
    const tx = await iron.tx(), page = (await iron.index()).compositions.find(comp => comp.dims === '2d');
    const param = tx.createParam(page.id, 'shared', 1);
    await tx.commit('create shared parameter');
    return param.id;
  \`)`) as any;
  assert.ok(created.ok && created.returned, JSON.stringify(created));
  const param = JSON.stringify(created.returned);
  const room = await writer.eval('return await __iron.scopes.remote().publish()') as any;
  const hello = await writer.eval(`
    const {schema} = JSON.parse(await __iron.save());
    const socket = window.writerSocket = new WebSocket('/sync/${room.id}?schema=' + schema);
    return await new Promise((resolve, reject) => {
      socket.onmessage = event => resolve(JSON.parse(event.data));
      socket.onclose = () => reject(Error('writer disconnected'));
    });`) as any;
  assert.equal(hello.type, 'hello');
  const joined = await reader.eval(`return await __iron.scopes.remote().follow('${room.id}')`) as any;
  assert.notEqual(joined.client, hello.client);
  assert.equal(joined.version, room.version);
  const edit = (host: PageHost, value: number) => host.eval(`return await __iron.code.run(\`
    const tx = await iron.tx(); tx.setParam(${param}, ${value}); return await tx.commit('edit');
  \`)`);
  const push = async (value: number) => {
    await edit(writer, value);
    const answer = await writer.eval(`
      const {ndjson} = await __iron.call('scope_log', [${room.version}]);
      return await new Promise((resolve, reject) => {
        writerSocket.onmessage = event => resolve(JSON.parse(event.data));
        writerSocket.onclose = () => reject(Error('writer disconnected'));
        writerSocket.send('{"type":"push","txs":[{"seq":${room.version - hello.head + 1},"tx":' + ndjson + '}]}');
      });`) as any;
    assert.equal(answer.outcomes[0].status, 'ack', JSON.stringify(answer));
    room.version++;
  };
  await push(42);
  const wait = async (body: string) => {
    const deadline = Date.now() + 5000;
    while (!(await reader.eval(body))) {
      assert.ok(Date.now() < deadline, JSON.stringify([await reader.eval('return __iron.scope()'), reader.errors]));
      await reader.page.waitForTimeout(25);
    }
  };
  await wait(`return (await __iron.call('scope_log',[0])).version === ${room.version}`);
  assert.equal(await reader.eval('return await __iron.save()'), await writer.eval('return await __iron.save()'));
  await edit(reader, 99);
  const edited = await reader.eval('return await __iron.save()');
  await push(43);
  await wait(`return __iron.scope().notice.includes('stopped')`);
  assert.equal(await reader.eval('return await __iron.save()'), edited);
  await reader.eval(`await __iron.scopes.open('${local}'); return true`);
  assert.equal(await reader.eval('return await __iron.save()'), original);
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  const download = reader.page.waitForRequest(`**/api/scopes/${room.id}`);
  await reader.page.route(`**/api/scopes/${room.id}`, async route => {
    await hold;
    await route.continue();
  });
  const joining = reader.eval(`return await __iron.scopes.remote().follow('${room.id}')`);
  await download;
  try {
    const result = await reader.eval(`return await __iron.code.run(\`
      const tx = await iron.tx(); tx.createComposition('Keep me', '2d'); return await tx.commit('local');
    \`)`) as any;
    assert.ok(result.returned.ok);
  } finally { release(); }
  await assert.rejects(joining, /document changed during room open|Room open interrupted/);
  assert.equal(await reader.eval('return __iron.scope().current.id'), local);
  assert.match(String(await reader.eval('return await __iron.save()')), /Keep me/);
  assert.deepEqual([...writer.errors, ...reader.errors], []);
  console.log('PASS: remote replay, local edit protection, independent local storage');
} finally {
  await Promise.all([reader.close(), writer.close()]);
}
