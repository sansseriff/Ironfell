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
const namedParams = (doc: Authored, name: string) => Object.keys(doc.facets.let).filter(id => doc.facets.name[id]?.text === name).length;
const snapshotVersion = (text: string) => {
  const version = Number(/"version":\s*(\d+)\s*[,}]/.exec(text.split('\n', 1)[0])?.[1]);
  assert.ok(Number.isSafeInteger(version), 'snapshot has no version');
  return version;
};

/** A sync connection's URL: /sync/{scope}?schema=N&protocol=2&replica=<32 hex>&after=N. */
const syncParams = (url: string, scope: string) => {
  const parsed = new URL(url);
  assert.equal(parsed.pathname, `/sync/${scope}`, url);
  const schema = parsed.searchParams.get('schema'), replica = parsed.searchParams.get('replica'), after = parsed.searchParams.get('after');
  assert.match(schema ?? '', /^\d+$/, `schema in ${url}`);
  assert.equal(parsed.searchParams.get('protocol'), '2', `protocol in ${url}`);
  assert.match(replica ?? '', /^[0-9a-f]{32}$/, `replica in ${url}`);
  assert.match(after ?? '', /^\d+$/, `after in ${url}`);
  return { schema: Number(schema), replica: replica!, after: Number(after) };
};

const timed = <T>(promise: Promise<T>, label: string, ms = 15_000): Promise<T> => {
  let timer!: ReturnType<typeof setTimeout>;
  return Promise.race([
    promise,
    new Promise<never>((_, reject) => { timer = setTimeout(() => reject(new Error(`Timed out: ${label}`)), ms); }),
  ]).finally(() => clearTimeout(timer));
};

const url = process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const [first, second] = await Promise.all([PageHost.launch(), PageHost.launch()]);

/**
 * Every sync connection `first` opens passes through here, so the smoke can
 * lose an ack and cut the connection (`dropNextAck`), hold a reconnect
 * (`gate`) and read what each connection sent and heard.
 */
type Wire = { url: string; opened: number; hello?: any; pushes: number[]; outcomes: any[]; cut?: number };
const wires: Wire[] = [];
let dropNextAck: ((outcomes: any[]) => void) | null = null;
let gate: Promise<void> | null = null;
await first.page.routeWebSocket(/\/sync\//, async ws => {
  const wire: Wire = { url: ws.url(), opened: Date.now(), pushes: [], outcomes: [] };
  wires.push(wire);
  if (gate) await gate; // the page's socket stays CONNECTING until connectToServer
  const server = ws.connectToServer();
  ws.onMessage(message => {
    if (wire.cut) return;
    const msg = JSON.parse(String(message));
    if (msg.type === 'push') wire.pushes.push(...msg.txs.map((p: { seq: number }) => p.seq));
    server.send(message);
  });
  server.onMessage(message => {
    if (wire.cut) return;
    const msg = JSON.parse(String(message));
    if (msg.type === 'hello') wire.hello = msg;
    if (msg.type === 'outcomes' && dropNextAck) {
      const lost = dropNextAck;
      dropNextAck = null;
      wire.cut = Date.now();
      // The server applied and acked; the page never hears it and sees the network drop.
      void ws.close({ code: 1006, reason: 'smoke: ack lost' }).catch(() => {});
      void server.close().catch(() => {});
      lost(msg.outcomes);
      return;
    }
    if (msg.type === 'outcomes') wire.outcomes.push(...msg.outcomes);
    ws.send(message);
  });
  // Forward closes by hand: a page-side 1006 must not reach WebSocket.close on the server side.
  ws.onClose(() => { void server.close().catch(() => {}); });
  server.onClose((code, reason) => { void ws.close({ code, reason }).catch(() => {}); });
});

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
  const opened = second.page.waitForEvent('websocket', { timeout: 10000 });
  const hello = opened.then(socket => socket.waitForEvent('framereceived', { timeout: 10000 }));
  await second.page.locator('[data-action="join"]').click({ timeout: 5000 });
  const joinSecond = JSON.parse(String((await hello).payload));
  const secondReplica = syncParams((await opened).url(), room.id);
  assert.equal(secondReplica.after, 0);
  assert.equal(joinSecond.through, 0);
  assert.deepEqual(joinSecond.rejected, []);
  await second.page.locator('[data-scope-menu] [data-room-state="live"]').waitFor({ timeout: 10000 });
  assert.equal(joinFirst.version, room.version);
  assert.equal(joinSecond.head, room.version);
  assert.notEqual(joinFirst.client, joinSecond.client);
  assert.equal(wires.length, 1);
  const firstReplica = syncParams(wires[0].url, room.id);
  assert.equal(firstReplica.after, 0);
  assert.equal(firstReplica.schema, secondReplica.schema);
  assert.notEqual(firstReplica.replica, secondReplica.replica);
  assert.equal(wires[0].hello?.through, 0);
  assert.deepEqual(wires[0].hello?.rejected, []);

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

  // Lost ack, offline edits (creates included), automatic reconnect: the
  // server applied the write whose ack was lost, so the reconnect's hello
  // says it decided it (`through`) and the replica resends only what came
  // after. Exactly once: every server version is accounted for.
  const serverVersion = async () => {
    const res = await fetch(new URL(`/api/scopes/${room.id}/snapshot`, url), { cache: 'no-store', signal: AbortSignal.timeout(5_000) });
    assert.equal(res.status, 200);
    return snapshotVersion(await res.text());
  };
  const awaitServer = async (label: string, check: (doc: Authored) => boolean) => {
    const deadline = Date.now() + 10_000;
    while (!check(await serverSnapshot(room.id))) {
      if (Date.now() >= deadline) assert.fail(`${label}: server never agreed`);
      await new Promise(resolve => setTimeout(resolve, 25));
    }
  };
  const roomState = (host: PageHost) => host.eval('return __iron.scope().room') as Promise<string | undefined>;
  const run = async (host: PageHost, script: string) => {
    const res = await host.eval(`return await __iron.code.run(${JSON.stringify(script)})`) as any;
    assert.ok(res?.ok && res.returned?.ok !== false, JSON.stringify(res));
    return res.returned;
  };

  const before = await serverVersion();
  const firstPushes = wires[0].pushes.length;
  let openGate!: () => void;
  gate = new Promise<void>(resolve => { openGate = resolve; });
  const lostAck = new Promise<any[]>(resolve => { dropNextAck = resolve; });
  const lost = await run(first, `
    const tx = await iron.tx(), page = (await iron.index()).compositions.find(comp => comp.dims === '2d');
    const lost = tx.createParam(page.id, 'lost', 5);
    tx.setParam(${JSON.stringify(alpha)}, 5);
    const done = await tx.commit('ack lost');
    return { ok: done.ok, lost: lost.id };
  `);
  const [ack] = await timed(lostAck, 'lost ack');
  const cutAt = wires[0].cut!;
  assert.equal(ack?.status, 'ack', JSON.stringify(ack));
  assert.equal(ack.version, before + 1, 'the lost write was applied once');
  assert.deepEqual(wires[0].pushes.slice(firstPushes), [ack.seq], 'the lost write went out in one push');
  await first.page.waitForFunction(`window.__iron.scope().room === 'offline'`, null, { timeout: 5_000 });

  const offlineCreate = await run(first, `
    const tx = await iron.tx(), page = (await iron.index()).compositions.find(comp => comp.dims === '2d');
    const made = tx.createParam(page.id, 'offline', 7);
    const done = await tx.commit('offline create');
    return { ok: done.ok, offline: made.id };
  `);
  const offlineParam = offlineCreate.offline as string;
  assert.ok(offlineParam && lost.lost, JSON.stringify([offlineCreate, lost]));
  await setParams(first, [[offlineParam, 8], [alpha, 6]], 'offline edit');
  await setParams(second, [[beta, 70]], 'second while first offline');
  await awaitServer('second while first offline', doc => paramValue(doc, beta) === 70);
  assert.equal(await roomState(first), 'offline', 'offline until the reconnect is let through');

  const deadline = Date.now() + 5_000;
  while (wires.length < 2 && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 25));
  assert.equal(wires.length, 2, 'first reconnects on its own');
  const reconnect = wires[1];
  const waited = reconnect.opened - cutAt;
  assert.ok(waited >= 900 && waited < 3_000, `reconnected after ${waited} ms, expected ~1 s`);
  assert.equal(await roomState(first), 'offline');
  gate = null;
  openGate();

  const converged = await awaitAgreement(
    'offline edits after a lost ack',
    doc => paramValue(doc, alpha) === 6 && paramValue(doc, beta) === 70 && paramValue(doc, offlineParam) === 8 && paramValue(doc, lost.lost) === 5,
  );
  assert.equal(namedParams(converged, 'lost'), 1, 'the write whose ack was lost exists once');
  assert.equal(namedParams(converged, 'offline'), 1, 'the offline create exists once');

  const resumed = syncParams(reconnect.url, room.id);
  assert.equal(resumed.replica, firstReplica.replica, 'the replica survives the reconnect');
  assert.equal(resumed.schema, firstReplica.schema);
  assert.equal(resumed.after, ack.seq - 1, 'the replica never heard the lost ack');
  assert.equal(reconnect.hello?.through, ack.seq, 'the hello says the server decided the lost write');
  assert.deepEqual(reconnect.hello?.rejected, []);
  assert.equal(reconnect.hello?.head, before + 2, 'the lost write and second\'s edit, nothing else');
  assert.deepEqual(reconnect.pushes, [ack.seq + 1, ack.seq + 2], 'only the two offline writes are resent, once each');
  assert.deepEqual(
    reconnect.outcomes,
    [{ status: 'ack', seq: ack.seq + 1, version: before + 3 }, { status: 'ack', seq: ack.seq + 2, version: before + 4 }],
  );
  assert.equal(await serverVersion(), before + 4, 'four writes, four versions: each applied exactly once');
  assert.equal(wires.length, 2, 'one reconnect');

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
  console.log('PASS: bidirectional sync, concurrent writes, snapshot agreement, remote-safe undo, lost ack and offline reconnect exactly once, local recovery, delayed join guard');
} finally {
  await Promise.all([second.close(), first.close()]);
}
