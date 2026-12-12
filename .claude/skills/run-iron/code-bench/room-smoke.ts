import assert from 'node:assert/strict';
import { isDeepStrictEqual } from 'node:util';
import { PageHost } from './page-host';

type Authored = {
  schema: number;
  scope: string;
  nodes: Record<string, unknown>;
  facets: Record<string, Record<string, any>>;
  relations: unknown[];
  solved: Record<string, unknown>;
};

const authored = (text: string): Authored => {
  const { schema, scope, nodes, facets, relations, solved } = JSON.parse(text);
  return { schema, scope, nodes, facets, relations, solved: solved ?? {} };
};

const paramValue = (doc: Authored, id: string) => doc.facets?.let?.[id]?.value;

const timed = <T>(promise: Promise<T>, label: string, ms = 15_000): Promise<T> => {
  let timer!: ReturnType<typeof setTimeout>;
  return Promise.race([
    promise,
    new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error(`Timed out: ${label}`)), ms); }),
  ]).finally(() => clearTimeout(timer));
};

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const [first, second] = await Promise.all([PageHost.launch(), PageHost.launch()]);
try {
  await Promise.all([first, second].map(async host => {
    await host.goto(url, 'window.__iron?.code');
    await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current', null, { timeout: 15_000 });
    host.takeLogs();
  }));

  const save = (host: PageHost) => host.eval('return await __iron.save()') as Promise<string>;
  const setParams = async (host: PageHost, updates: [string, number][], label: string) => {
    const ops = updates.map(([id, value]) => `tx.setParam(${JSON.stringify(id)}, ${value});`).join(' ');
    const script = `const tx = await iron.tx(); ${ops} return await tx.commit(${JSON.stringify(label)});`;
    const res = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
    assert.ok(res?.ok && res.returned?.ok, JSON.stringify(res));
  };
  const serverSnapshot = async (id: string) => {
    const res = await fetch(new URL(`/api/scopes/${id}/snapshot`, url), { cache: 'no-store', signal: AbortSignal.timeout(5_000) });
    assert.equal(res.status, 200, `GET /api/scopes/${id}/snapshot -> ${res.status}`);
    return authored(await res.text());
  };

  const local = await second.eval('return __iron.scope().current.id') as string;
  const original = await save(second);

  const created = await first.eval(`return await __iron.code.run(\`
    const tx = await iron.tx(), page = (await iron.index()).compositions.find(comp => comp.dims === '2d');
    const alpha = tx.createParam(page.id, 'alpha', 1);
    const beta = tx.createParam(page.id, 'beta', 10);
    const shared = tx.createParam(page.id, 'shared', 0);
    await tx.commit('create shared parameters');
    return { alpha: alpha.id, beta: beta.id, shared: shared.id };
  \`)`) as any;
  assert.ok(created.ok && created.returned?.alpha && created.returned?.beta && created.returned?.shared, JSON.stringify(created));
  const { alpha, beta, shared } = created.returned as { alpha: string; beta: string; shared: string };

  await first.page.locator('[data-scope-menu]').click({ timeout: 5000 });
  const upload = first.page.waitForResponse(response => response.request().method() === 'PUT' && response.url().includes('/api/scopes/'), { timeout: 10000 });
  await first.page.locator('[data-action="publish"]').click({ timeout: 5000 });
  const room = await (await upload).json() as { id: string; version: number };
  assert.ok(room?.id && typeof room.version === 'number', JSON.stringify(room));
  assert.equal(await first.page.locator('[data-share-id]').textContent({ timeout: 5000 }), room.id);
  await first.page.keyboard.press('Escape');

  const joinFirst = await timed(first.eval(`return await __iron.scopes.remote().join(${JSON.stringify(room.id)})`), 'first join') as any;
  await second.page.locator('[data-scope-menu]').click({ timeout: 5000 });
  await second.page.locator('[data-join-id]').fill(room.id, { timeout: 5000 });
  const hello = second.page.waitForEvent('websocket', { timeout: 10000 }).then(socket => socket.waitForEvent('framereceived', { timeout: 10000 }));
  await second.page.locator('[data-action="join"]').click({ timeout: 5000 });
  const joinSecond = JSON.parse(String((await hello).payload));
  await second.page.locator('[data-scope-menu] [data-room-state="live"]').waitFor({ timeout: 10000 });
  assert.equal(joinFirst.version, room.version);
  assert.equal(joinSecond.head, room.version);
  assert.notEqual(joinFirst.client, joinSecond.client);

  const awaitAgreement = async (label: string, check: (doc: Authored) => boolean, timeoutMs = 10_000) => {
    const deadline = Date.now() + timeoutMs;
    while (true) {
      const [firstText, secondText, serverDoc, firstState, secondState] = await Promise.all([
        save(first),
        save(second),
        serverSnapshot(room.id),
        first.eval('return __iron.scope()') as Promise<any>,
        second.eval('return __iron.scope()') as Promise<any>,
      ]);
      assert.notEqual(firstState?.room, 'stopped', `${label}: first stopped (${JSON.stringify(firstState)})`);
      assert.notEqual(secondState?.room, 'stopped', `${label}: second stopped (${JSON.stringify(secondState)})`);
      const firstDoc = authored(firstText);
      const secondDoc = authored(secondText);
      if (
        firstState?.room === 'live'
        && secondState?.room === 'live'
        && check(serverDoc)
        && isDeepStrictEqual(firstDoc, serverDoc)
        && isDeepStrictEqual(secondDoc, serverDoc)
      ) {
        return serverDoc;
      }
      if (Date.now() >= deadline) {
        assert.deepEqual(firstDoc, serverDoc, `${label}: first disagrees with server`);
        assert.deepEqual(secondDoc, serverDoc, `${label}: second disagrees with server`);
        assert.fail(`${label}: condition unmet (alpha=${paramValue(serverDoc, alpha)}, beta=${paramValue(serverDoc, beta)}, shared=${paramValue(serverDoc, shared)}, states=${JSON.stringify([firstState, secondState])}, errors=${JSON.stringify([first.errors, second.errors])})`);
      }
      await new Promise(resolve => setTimeout(resolve, 25));
    }
  };

  await awaitAgreement('initial join', doc => paramValue(doc, alpha) === 1 && paramValue(doc, beta) === 10 && paramValue(doc, shared) === 0);

  // Edits in both directions
  await setParams(first, [[alpha, 2]], 'first edit');
  await awaitAgreement('first -> second', doc => paramValue(doc, alpha) === 2 && paramValue(doc, beta) === 10);
  assert.equal(await second.eval('return __iron.protocolState().canUndo'), false);

  await setParams(second, [[beta, 20]], 'second edit');
  await awaitAgreement('second -> first', doc => paramValue(doc, alpha) === 2 && paramValue(doc, beta) === 20);

  // Concurrent writes (disjoint + contested)
  await Promise.all([
    setParams(first, [[alpha, 3], [shared, 100]], 'first concurrent'),
    setParams(second, [[beta, 30], [shared, 200]], 'second concurrent'),
  ]);
  await awaitAgreement(
    'concurrent writes',
    doc => paramValue(doc, alpha) === 3 && paramValue(doc, beta) === 30 && (paramValue(doc, shared) === 100 || paramValue(doc, shared) === 200),
  );

  // Undo after remote writes (different property + same property preserved)
  await setParams(first, [[alpha, 4], [shared, 500]], 'first before remote');
  await awaitAgreement('first before remote', doc => paramValue(doc, alpha) === 4 && paramValue(doc, beta) === 30 && paramValue(doc, shared) === 500);
  await setParams(second, [[beta, 40], [shared, 600]], 'second remote write');
  await awaitAgreement('second remote write', doc => paramValue(doc, alpha) === 4 && paramValue(doc, beta) === 40 && paramValue(doc, shared) === 600);

  await first.eval('__iron.undo(); return true');
  await awaitAgreement('first undo after remote write', doc => paramValue(doc, alpha) === 3 && paramValue(doc, beta) === 40 && paramValue(doc, shared) === 600);

  await second.eval('__iron.undo(); return true');
  await awaitAgreement('second undo after remote undo', doc => paramValue(doc, alpha) === 3 && paramValue(doc, beta) === 30 && paramValue(doc, shared) === 500);

  // Independent local scope recovery
  await second.eval(`await __iron.scopes.open(${JSON.stringify(local)}); return true`);
  assert.equal(await second.eval('return __iron.scope().current.id'), local);
  assert.equal(await save(second), original);

  // Delayed join guard
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  const download = second.page.waitForRequest(`**/api/scopes/${room.id}`, { timeout: 10_000 });
  await second.page.route(`**/api/scopes/${room.id}`, async route => {
    await hold;
    await route.continue();
  });
  const joining = second.eval(`return await __iron.scopes.remote().join(${JSON.stringify(room.id)})`);
  joining.catch(() => {});
  try {
    await download;
    const result = await second.eval(`return await __iron.code.run(${JSON.stringify(
      `const tx = await iron.tx(); tx.createComposition('Keep me', '2d'); return await tx.commit('local');`,
    )})`) as any;
    assert.ok(result?.ok && result.returned?.ok, JSON.stringify(result));
  } finally {
    release();
  }
  await assert.rejects(timed(joining, 'delayed join guard'), /document changed during room open|Room open interrupted/);
  assert.equal(await second.eval('return __iron.scope().current.id'), local);
  assert.match(await save(second), /Keep me/);

  assert.deepEqual([...first.errors, ...second.errors], []);
  console.log('PASS: bidirectional sync, concurrent writes, snapshot agreement, remote-safe undo, local recovery, delayed join guard');
} finally {
  await Promise.all([second.close(), first.close()]);
}
