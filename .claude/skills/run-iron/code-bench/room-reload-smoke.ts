import assert from 'node:assert/strict';
import { PageHost } from './page-host';

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const host = await PageHost.launch();
try {
  await host.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
  const boot = async () => {
    await host.goto(url, 'window.__iron?.code');
    await host.signIn();
    await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current', null, { timeout: 15000 });
  };
  await boot();
  const room = await host.eval('return await __iron.scopes.remote().publish()') as { id: string; version: number };
  const join = () => host.eval(`return await __iron.scopes.remote().join("${room.id}")`);
  const snapshot = async () => {
    const response = await host.get(new URL('/api/scopes/' + room.id + '/snapshot', url));
    assert.equal(response.status, 200);
    return response.json() as Promise<{ version: number }>;
  };
  // A rejected engine install must not leave an empty journal in OPFS.
  const download = '**/api/scopes/' + room.id;
  await host.page.route(download, route => route.fulfill({ status: 200, json: {} }));
  await assert.rejects(join());
  assert.equal(await host.eval(`
    const { OpfsScopeStorage } = await import('/Ironfell/src-ui/runtime/scope_storage.ts');
    return await new OpfsScopeStorage().readRoom("${room.id}");
  `), null);
  await host.page.unroute(download);
  await host.page.evaluate(() => {
    const send = WebSocket.prototype.send;
    WebSocket.prototype.send = function (data) {
      if (this.url.includes('/sync/') && JSON.parse(String(data)).type === 'push') {
        this.close();
        return;
      }
      send.call(this, data);
    };
  });
  await join();
  const result = await host.eval(`return await __iron.code.run('const tx = await iron.tx(); tx.createComposition("Recovered edit", "2d"); return await tx.commit("before reload");')`) as any;
  assert.ok(result.ok && result.returned.ok, JSON.stringify(result));
  await host.page.waitForFunction('window.__iron.scope().room === "offline"', null, { timeout: 10000 });
  assert.equal((await snapshot()).version, room.version);
  // The current scope URL must reopen its cached replica without a second join.
  await host.page.reload();
  await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current', null, {timeout: 15000});
  await host.page.waitForFunction('window.__iron.scope().room === "live"', null, { timeout: 10000 });
  const recovered = await snapshot();
  assert.equal(recovered.version, room.version + 1);
  assert.match(JSON.stringify(recovered), /Recovered edit/);
  assert.match(await host.eval('return await __iron.save()') as string, /Recovered edit/);
  assert.deepEqual(host.errors, []);
  // A cached replica owns its lock even when the relay is unavailable.
  await host.page.route(download, route => route.fulfill({ status: 503 }));
  await host.page.reload();
  await host.page.waitForFunction('window.__iron?.scope().room === "cached"', null, { timeout: 15000 });
  const refused = await host.eval(`return await __iron.code.run('const tx = await iron.tx(); tx.createComposition("Forbidden", "2d"); return await tx.commit("cached");')`) as any;
  assert.ok(!(refused.ok && refused.returned.ok));
  assert.doesNotMatch(await host.eval('return await __iron.save()') as string, /Forbidden/);
  await host.page.unroute(download);
  await host.eval(`return await __iron.scopes.open("${room.id}")`);
  await host.page.waitForFunction('window.__iron.scope().room === "live"', null, { timeout: 10000 });
  assert.equal((await snapshot()).version, recovered.version);
  // A different browser has no local cache, lock or replica record.
  const fresh = await PageHost.launch();
  try {
    await fresh.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
    const link = new URL(url);
    link.searchParams.delete('new');
    link.searchParams.set('scope', room.id);
    await fresh.goto(new URL(link.pathname, link).href);
    await fresh.signIn();
    await fresh.goto(link.href, 'window.__iron?.code');
    await fresh.page.waitForFunction('window.__iron.scope().room === "live"', null, { timeout: 15000 });
    assert.equal(await fresh.eval('return __iron.scope().current.id'), room.id);
    assert.match(await fresh.eval('return await __iron.save()') as string, /Recovered edit/);
    assert.deepEqual(fresh.errors, []);
  } finally {
    await fresh.close();
  }
  console.log('PASS: unsent room create survives browser reload and rejoins exactly once');
} finally {
  await host.close();
}
