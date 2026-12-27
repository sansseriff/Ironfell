/** AF-48 step 2. The source workspace against the real editor: bounded list, read and search,
 * guarded edits to two models, a kernel's owner and a parameter in one transaction, and a peer
 * edit between inspection and commit (in one script, and across a failed draft's retry) that
 * neither lands under the agent's edit nor is overwritten by it. One undo restores everything. */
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
    const tx = await iron.tx(), page = tx.createComposition("Sources", "2d");
    const n = tx.createParam(page, "Length", 5);
    const bars = [1, 2].map(factor => tx.createCodeModel(page, {
      name: "Bar " + factor, inputs: { n },
      source: "defineModel(({ n }, ui) => {\\n  const scale = " + factor + ";\\n  return { scene: [ui.rect({ key: 'bar', x: 20, y: " +
        (factor * 40) + ", width: () => scale * n(), height: 12, fill: '#2456e6' })] };\\n})"
    }));
    tx.defineComponent("Gauge", { width: 80, height: 20, inputs: { v: 1 }, kernel: "defineModel(({ v }) => ({ outputs: { v } }))" });
    const result = await tx.commit("Seed sources");
    if (!result.ok) throw Error(JSON.stringify(result.errors));
    return [page.id, n.id, ...bars.map(b => b.id)];
  `);
  const refs = `const [page, n, a, b] = ${JSON.stringify(ids)};`;
  const [, , aId, bId] = ids as string[];
  const read = () => run(refs + `
    const idx = await iron.index();
    return { value: idx.params.find(p => p.id === n).value,
      sources: await Promise.all([a,b].map(async id => (await iron.get(id)).source)),
      widths: await Promise.all([a,b].map(async id => {
        const { bounds } = (await iron.sceneItems(id)).find(s => s.key === "bar");
        return bounds[2] - bounds[0];
      })) };
  `);
  /** Another participant's edit to b, through its own transaction. */
  const peer = (old: string, replacement: string) => run(refs + `
    const tx = await iron.tx(); tx.editModel(b, ${JSON.stringify(old)}, ${JSON.stringify(replacement)});
    const r = await tx.commit("Peer note"); if (!r.ok) throw Error(JSON.stringify(r.errors)); return r.version;`);

  // 1. Bounded reads: owners, revisions, numbered lines and compact matches.
  const look = await run(`
    const list = await iron.source.list();
    const found = await iron.source.search(/const scale = \\d+/, { context: 0 });
    const lines = await iron.source.read(found.matches[1].id, { around: found.matches[1].line });
    return { list: list.sources.map(s => ({ id: s.id, kind: s.kind, owner: s.owner.kind, editable: s.editable, rev: s.rev, lines: s.lines })),
      matches: found.matches.map(m => ({ id: m.id, line: m.line, match: m.match, rev: m.rev, text: m.text })), read: lines };
  `);
  const models = look.list.filter((s: any) => s.kind === 'model');
  assert.deepEqual(models.map((s: any) => [s.id, s.editable, s.lines]), [[aId, true, 4], [bId, true, 4]]);
  assert.ok(look.list.some((s: any) => s.kind === 'kernel' && s.owner === 'definition'), JSON.stringify(look.list));
  assert.deepEqual(look.matches.map((m: any) => [m.id, m.line, m.match]), [[aId, 2, 'const scale = 1'], [bId, 2, 'const scale = 2']]);
  assert.equal(look.matches[0].text, '>2 |   const scale = 1;');
  assert.match(look.read.text, />2 \|   const scale = 2;/);
  assert.equal(look.read.rev, look.matches[1].rev);
  const start = await read();
  assert.deepEqual(start.widths, [5, 10]);

  // 2. A peer edits b after the agent's search: the batch built from that search is refused whole.
  const batch = (matches: { id: string; match: string; rev: string }[]) => refs + `
    const tx = await iron.tx();
    for (const m of ${JSON.stringify(matches)}) tx.editModel(m.id, m.match, m.match.replace(/\\d+$/, d => String(d * 3 + 1)), { rev: m.rev });
    tx.setParam(n, 7);
    return await tx.commit("Scale both bars");`;
  await peer('return {', 'return /* peer one */ {');
  const afterPeer = await read();
  const refused = await run(batch(look.matches));
  assert.equal(refused.ok, false);
  assert.match(refused.errors.join('\n'), new RegExp(`${bId} changed since it was read`));
  assert.deepEqual(await read(), afterPeer);

  // 3. The same batch from a fresh read: one commit, diffs, the peer's note kept, widths follow.
  const fresh = await run(`return (await iron.source.search(/const scale = \\d+/)).matches.map(m => ({ id: m.id, match: m.match, rev: m.rev }));`);
  const done = await run(batch(fresh));
  assert.ok(done.ok, JSON.stringify(done.errors));
  assert.deepEqual(done.sources.map((s: any) => s.diff), ['@@ line 2\n-   const scale = 1;\n+   const scale = 4;', '@@ line 2\n-   const scale = 2;\n+   const scale = 7;']);
  const changed = await read();
  assert.equal(changed.value, 7);
  assert.deepEqual(changed.widths, [28, 49]);
  assert.match(changed.sources[1], /const scale = 7;\n  return \/\* peer one \*\/ \{/);
  assert.ok((await run('return await iron.undo()')).ok);
  assert.deepEqual(await read(), afterPeer);

  // 4. Across a failed draft: a peer edit after the failure refuses the retry until accepted; even
  //    then the stale revision guard keeps the peer's work, and a draft that rereads succeeds.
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
  // Built from the stale search (step 1): b's revision predates the peer note.
  const failed = await call('iron_run', { script: batch(look.matches) });
  assert.equal(failed.structuredContent.failure, 'rejected');
  assert.equal(failed.structuredContent.committed, 'none');
  const { draft } = failed.structuredContent;
  await peer('defineModel(({ n }, ui) => {', 'defineModel(({ n }, ui) => { // peer two');
  const afterSecond = await read();
  const blocked = await call('iron_draft', { action: 'retry', draft, revision: 1 });
  assert.equal(blocked.structuredContent.stale, true, JSON.stringify(blocked.structuredContent));
  assert.deepEqual(await read(), afterSecond);
  const guarded = await call('iron_draft', { action: 'retry', draft, revision: 1, acceptChanges: true });
  assert.equal(guarded.structuredContent.failure, 'rejected');
  assert.deepEqual(await read(), afterSecond);
  const reread = await call('iron_draft', {
    action: 'patch', draft, revision: 1, retry: true,
    edits: [{ old: `for (const m of ${JSON.stringify(look.matches)})`, new: 'for (const m of (await iron.source.search(/const scale = \\d+/)).matches)' }],
  });
  assert.ok(!reread.isError, JSON.stringify(reread.structuredContent ?? reread.content));
  const final = await read();
  assert.equal(final.value, 7);
  assert.deepEqual(final.widths, [28, 49]);
  assert.ok(final.sources[1].includes('peer one') && final.sources[1].includes('peer two'), final.sources[1]);
  assert.ok((await run('return await iron.undo()')).ok);
  assert.deepEqual(await read(), afterSecond);
  // Reinstall the identical snapshot. Even explicit acceptance of peer changes
  // must not redirect a failed script to a different document installation.
  const beforeReload = await run('return await iron.runIdentity()');
  const pending = await call('iron_run', { script: 'throw Error("before reload")' });
  await host.eval('await __iron.load(await __iron.save()); return true');
  await host.eval(`
    for (let i = 0; i < 120; i++) {
      await new Promise(requestAnimationFrame);
      if ((await __iron.command({ op: 'version' })).instance !== ${JSON.stringify(beforeReload.instance)}) break;
    }
    await new Promise(requestAnimationFrame);
    return true;`);
  const afterReload = await run('return await iron.runIdentity()');
  assert.equal(afterReload.version, beforeReload.version);
  assert.notEqual(afterReload.instance, beforeReload.instance);
  const replaced = await call('iron_draft', {
    action: 'patch', draft: pending.structuredContent.draft, revision: 1, retry: true, acceptChanges: true,
    edits: [{ old: 'throw Error("before reload")', new: 'return "should not run"' }],
  });
  assert.equal(replaced.structuredContent?.stale, true, JSON.stringify(replaced));
  assert.match(replaced.structuredContent.error, /reloaded or replaced/);
  assert.deepEqual(host.errors.filter(e => !(e === 'Failed to load resource: net::ERR_CONNECTION_REFUSED' && refusedPairings-- > 0)), []);
  console.log('PASS: source list/read/search bounded with revisions, peer edit refused a stale batch whole, fresh batch edited two models and a parameter with diffs keeping the peer edit, draft retry refused after a peer edit until accepted and still guarded, one undo restored each step, same-version reload refused');
} finally {
  await host.close();
}
