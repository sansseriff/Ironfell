import assert from 'node:assert/strict';
import { once } from 'node:events';
import { randomBytes } from 'node:crypto';
import { createAgentBridge } from '../../../../scripts/agent-bridge/server';
import type { Runtime } from '../../../../scripts/agent-bridge/runtimes';
import { PageHost } from './page-host';

for (const runtime of ['worker', 'main']) {
  const host = await PageHost.launch();
  try {
    await host.page.route('http://127.0.0.1:4318/**', route => route.fulfill({ json: {} }));
    const url = new URL(process.env.IRON_URL ?? 'http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0');
    url.searchParams.set('runtime', runtime);
    await host.goto(url.href, 'window.__iron?.code');
    await host.page.waitForFunction('window.__documentOpened !== undefined');
    const script = `
      const page = (await iron.index()).compositions.find(c => c.name === 'main').id;
      const tx = await iron.tx();
      const param = tx.createParam(page, 'level', 1);
      tx.createNode(page, 'rect', {x:10,y:10,width:80,height:50});
      const commit = await tx.commit();
      if (!commit.ok) throw Error(JSON.stringify(commit));
      const picture = iron.capture(page);
      const draft = await iron.tx();
      draft.setParam(param.id, 2);
      const preview = draft.preview({composition:page});
      const capture = await picture;
      const peer = await iron.tx();
      peer.setParam(param.id, 3);
      const next = await peer.commit();
      const shot = await preview;
      return {version:commit.version, captured:capture.version, preview:shot.version, ok:shot.ok, errors:shot.errors, next:next.version};
    `;
    const result = await host.eval(`return __iron.code.run(${JSON.stringify(script)})`) as any;
    assert.ok(result.ok, result.error);
    const r = result.returned;
    assert.ok(r.ok && r.next > r.version, JSON.stringify(r));
    assert.equal(r.captured, r.version);
    assert.equal(r.preview, r.version);
    console.log('PASS:', runtime, 'immediate capture and snapshot preview retain the committed revision');
    const token = randomBytes(24).toString('hex');
    let received: string | undefined;
    const mock: Runtime = async request => {
      received = request.messages.flatMap(m => m.images ?? [])[0]?.data;
      return { text: received ? 'Done.' : '<look picture="main"/>' };
    };
    const bridge = createAgentBridge({
      token, allowPairing: true, origins: [url.origin], runtimes: { codex: mock, claude: mock },
      models: { codex: async () => [], claude: async () => [] },
    });
    try {
      bridge.server.listen(0, '127.0.0.1');
      await once(bridge.server, 'listening');
      const endpoint = 'http://127.0.0.1:' + (bridge.server.address() as { port: number }).port;
      const sdk = await host.eval(`
        __iron.configureAgent(${JSON.stringify({ provider: 'codex', endpoint, token })});
        await __iron.ask('Inspect the page');
        return (await __iron.code.capture('main')).data;
      `);
      assert.ok(received && received === sdk, 'chat and SDK must return the same PNG');
      console.log('PASS:', runtime, 'mock chat and SDK returned identical PNGs');
    } finally { bridge.stop(); }
    if (process.env.IRON_TEST_RELAY && runtime === 'worker') {
      const remote = await host.eval(`
        const api = __iron, server = api.scopes.remote();
        const {id, version} = await server.publish();
        await server.join(id, version);
        await api.scopes.create('empty', 'Visible');
        const before = await api.command({op:'version'});
        const run = await api.runInDocument(id, "const tx = await iron.tx(); tx.createComposition('From agent','2d'); return tx.commit()");
        const after = await api.command({op:'version'});
        await api.scopes.open(id);
        return {before, after, run, names:(await api.code.index()).compositions.map(p => p.name)};
      `) as any;
      assert.ok(remote.run.ok && remote.run.returned.ok, JSON.stringify(remote));
      assert.deepEqual(remote.before, remote.after);
      assert.ok(remote.names.includes('From agent'), JSON.stringify(remote.names));
      console.log('PASS: detached room commit acknowledged and reopened while the editor stayed on another document');
    }
    assert.deepEqual(host.errors, []);
  } finally { await host.browser.close(); }
}
