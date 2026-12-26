/** AF-48 baseline. Two guarded source changes and a parameter in one SDK call.
 * Exercises the real document planner, disposable preview, live commit and undo. */
import assert from 'node:assert/strict';
import { McpRegistry } from '../../../../src-agent/mcp/registry';
import { createMcpHandler } from '../../../../src-agent/mcp/server';
import { PageHost } from './page-host';

const host = await PageHost.launch({ size: '1300x900@1' });
try {
  // This test exercises the SDK without a running native agent sidecar.
  let refusedPairings = 0;
  host.page.on('requestfailed', request => {
    if (request.url() === 'http://127.0.0.1:4319/pair' && request.failure()?.errorText === 'net::ERR_CONNECTION_REFUSED') refusedPairings++;
  });
  await host.goto(process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty', 'window.__iron?.code');
  await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
  const run = async (script: string) => {
    const r = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
    assert.ok(r.ok, r.error);
    return r.returned;
  };
  const ids = await run(`
    const tx = await iron.tx(), page = tx.createComposition("Batch", "2d");
    const n = tx.createParam(page, "Length", 5);
    const bars = [1, 2].map(factor => tx.createCodeModel(page, {
      name: "Bar " + factor, inputs: { n },
      source: "defineModel(({ n }, ui) => { const scale = " + factor + "; return { scene: [ui.rect({ key: 'bar', x: 20, y: " +
        (factor * 40) + ", width: () => scale * n(), height: 12, fill: '#2456e6' })] }; })"
    }));
    const result = await tx.commit("Seed bars");
    if (!result.ok) throw Error(JSON.stringify(result.errors));
    return [page.id, n.id, ...bars.map(b => b.id)];
  `);
  const refs = `const [page, n, a, b] = ${JSON.stringify(ids)};`;
  const read = () => run(refs + `
    const idx = await iron.index();
    return { value: idx.params.find(p => p.id === n).value,
      sources: await Promise.all([a,b].map(async id => (await iron.get(id)).source)),
      widths: await Promise.all([a,b].map(async id => {
        const { bounds } = (await iron.sceneItems(id)).find(s => s.key === "bar");
        return bounds[2] - bounds[0];
      })) };
  `);
  const start = await read();
  assert.deepEqual(start.widths, [5, 10]);
  const batch = (old: number) => refs + `
    const tx = await iron.tx();
    tx.editModel(a, "scale = 1", "scale = 3");
    tx.setParam(n, 7);
    tx.editModel(b, "scale = ${old}", "scale = 4");
  `;
  const before = await host.eval('return await __iron.save()');
  // Run the native tool handler in-process, relaying to the real editor without a paid provider.
  const endpoint = 'http://127.0.0.1:1/mcp';
  const registry = new McpRegistry(() => endpoint);
  const authorization = registry.issue({ threadId: 'smoke', provider: 'claude' }).authorizationHeader;
  const document = await host.eval('return __iron.scope().current.id') as string;
  const handler = createMcpHandler({
    registry, dataDir: import.meta.dir, boundDocument: () => document,
    sendCard() {}, showHtml() {}, askUser: async () => ({ cancelled: true, reason: 'smoke' }),
    async relay(_, tool, args) {
      assert.equal(tool, 'iron_run');
      assert.equal(args.document ?? document, document);
      return host.eval(`return await __iron.code.run(${JSON.stringify(args.script)})`);
    },
  });
  const call = async (name: string, args: object) => {
    const response = await handler(new Request(endpoint, {
      method: 'POST', headers: { host: '127.0.0.1:1', authorization, 'content-type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }),
    }));
    return (await response.json()).result;
  };
  const failed = await call('iron_run', { script: batch(99) + 'return await tx.commit("Stale second source");' });
  assert.equal(failed.structuredContent.failure, 'rejected');
  assert.equal(failed.structuredContent.committed, 'none');
  const { draft, revision } = failed.structuredContent;
  const repaired = `
    const preview = await tx.preview({ composition: page });
    if (!preview.ok) throw Error(JSON.stringify(preview.errors));
    const live = (await iron.index()).params.find(p => p.id === n).value;
    const commit = await tx.commit("Resize both bars");
    return { live, ok: commit.ok, errors: commit.errors };
  `;
  const patch = {
    action: 'patch', draft, revision, retry: true,
    edits: [{ old: 'scale = 99', new: 'scale = 2' }, { old: 'return await tx.commit("Stale second source");', new: repaired }],
  };
  assert.ok((await call('iron_draft', { ...patch, revision: 0 })).isError);
  assert.equal(await host.eval('return await __iron.save()') === before, true);
  const retried = await call('iron_draft', patch);
  assert.ok(!retried.isError, JSON.stringify(retried.structuredContent));
  const result = JSON.parse(retried.content[1].text).returned;
  assert.equal(result.live, 5);
  assert.ok(result.ok, JSON.stringify(result.errors));
  const changed = await read();
  assert.equal(changed.value, 7);
  assert.deepEqual(changed.widths, [21, 28]);
  assert.ok((await run('return await iron.undo()')).ok);
  assert.deepEqual(await read(), start);
  assert.deepEqual(host.errors.filter(e => !(e === 'Failed to load resource: net::ERR_CONNECTION_REFUSED' && refusedPairings-- > 0)), []);
  console.log('PASS: stale source rejected atomically, preview isolated, two models and a parameter edited together, one undo restored sources and geometry');
} finally {
  await host.close();
}
