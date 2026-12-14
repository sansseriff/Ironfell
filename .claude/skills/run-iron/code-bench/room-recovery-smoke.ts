import assert from 'node:assert/strict';
import { PageHost } from './page-host';

/**
 * Room recovery: a malformed frame, then a version gap, each reaches the engine
 * in the same `room_exchange` as a new local write. The room reconnects once with
 * the same replica and sends that write once. Then a failing `writeRoom` (the
 * outbox journal) stops the room: later commits are refused and nothing it did not
 * journal goes on the wire.
 *
 * Runs in the worker runtime: the fault goes into the engine call at
 * `Worker.prototype.postMessage`, the first `room_exchange` posted after a
 * `tx_apply`, so the worker applies the write before it reads the bad frame.
 */
const link = new URL(process.env.IRON_URL ?? 'http://localhost:5197/Ironfell/?gfx=webgl2&new=empty&showcase=0');
link.searchParams.set('runtime', 'worker');
const url = link.href;

type Wire = { url: string; pushes: number[]; outcomes: any[] };
const wires: Wire[] = [];
const host = await PageHost.launch();
await host.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
await host.page.routeWebSocket(/\/sync\//, ws => {
  const wire: Wire = { url: ws.url(), pushes: [], outcomes: [] };
  wires.push(wire);
  const server = ws.connectToServer();
  ws.onMessage(message => {
    const msg = JSON.parse(String(message));
    if (msg.type === 'push') wire.pushes.push(...msg.txs.map((p: { seq: number }) => p.seq));
    server.send(message);
  });
  server.onMessage(message => {
    const msg = JSON.parse(String(message));
    if (msg.type === 'outcomes') wire.outcomes.push(...msg.outcomes);
    ws.send(message);
  });
  ws.onClose(() => { void server.close().catch(() => {}); });
  server.onClose((code, reason) => { void ws.close({ code, reason }).catch(() => {}); });
});

const pause = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));
const syncParams = (wire: Wire) => {
  const p = new URL(wire.url).searchParams;
  return { replica: p.get('replica'), schema: p.get('schema'), after: Number(p.get('after')) };
};

try {
  await host.goto(url, 'window.__iron?.code');
  await host.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current', null, { timeout: 15_000 });

  // Faults and journal failures, armed from the smoke.
  await host.page.evaluate(() => {
    const w = window as any;
    w.__roomFault = { frame: null as string | null, armed: false, injected: 0 };
    w.__failRoomWrite = false;
    w.__roomWriteFailures = 0;
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (this: Worker, msg: any, ...rest: any[]) {
      const fault = w.__roomFault;
      if (msg?.ty === 'documentCall' && fault.frame) {
        if (msg.fn === 'tx_apply') fault.armed = true;
        else if (msg.fn === 'room_exchange' && fault.armed) {
          const [scope, client, frames] = msg.args;
          msg = { ...msg, args: [scope, client, [...frames, fault.frame]] };
          fault.frame = null;
          fault.armed = false;
          fault.injected++;
        }
      }
      return (post as any).call(this, msg, ...rest);
    } as typeof Worker.prototype.postMessage;
    const writable = FileSystemFileHandle.prototype.createWritable;
    FileSystemFileHandle.prototype.createWritable = function (this: FileSystemFileHandle, ...args: any[]) {
      if (w.__failRoomWrite && this.name === 'pending.json') {
        w.__roomWriteFailures++;
        return Promise.reject(new DOMException('smoke: journal write failed', 'QuotaExceededError'));
      }
      return (writable as any).apply(this, args);
    } as typeof FileSystemFileHandle.prototype.createWritable;
  });

  const room = await host.eval('return await __iron.scopes.remote().publish()') as { id: string; version: number };
  await host.eval(`return await __iron.scopes.remote().join(${JSON.stringify(room.id)})`);
  const status = () => host.eval('return __iron.scope().room') as Promise<string>;
  const waitStatus = (want: string, ms = 10_000) =>
    host.page.waitForFunction(`window.__iron.scope().room === ${JSON.stringify(want)}`, null, { timeout: ms });
  await waitStatus('live');

  const snapshot = async () => {
    const res = await fetch(new URL(`/api/scopes/${room.id}/snapshot`, url), { cache: 'no-store', signal: AbortSignal.timeout(5_000) });
    assert.equal(res.status, 200);
    return res.json() as Promise<{ version: number; facets?: { name?: Record<string, { text?: string }> } }>;
  };
  const named = (doc: Awaited<ReturnType<typeof snapshot>>, name: string) =>
    Object.values(doc.facets?.name ?? {}).filter(n => n.text === name).length;
  const awaitServer = async (label: string, check: (doc: Awaited<ReturnType<typeof snapshot>>) => boolean) => {
    const deadline = Date.now() + 10_000;
    for (;;) {
      const doc = await snapshot();
      if (check(doc)) return doc;
      if (Date.now() > deadline) throw new Error(`server never reached: ${label} (version ${doc.version})`);
      await pause(100);
    }
  };
  const create = (name: string) => host.eval(`return await __iron.code.run(${JSON.stringify(
    `const tx = await iron.tx(); tx.createComposition(${JSON.stringify(name)}, '2d'); return await tx.commit(${JSON.stringify(name)});`,
  )})`) as Promise<any>;

  // One acked write, so the replica's `after` is past zero before any fault.
  const warm = await create('Before faults');
  assert.ok(warm?.ok && warm.returned?.ok, JSON.stringify(warm));
  await awaitServer('warm-up write', doc => doc.version === room.version + 1);
  await waitStatus('live');
  assert.equal(wires.length, 1);
  const origin = syncParams(wires[0]);
  assert.match(origin.replica ?? '', /^[0-9a-f]{32}$/);

  const faults: [string, string][] = [
    ['malformed', JSON.stringify({ type: 'changes', client: 4_242, txs: 'not a list' })],
    ['gap', JSON.stringify({ type: 'changes', client: 4_242, txs: [{ version: 1_000_000, label: 'gap', actor: 'human', ts: 0, ops: [], inverse: [] }] })],
  ];
  for (const [kind, frame] of faults) {
    const before = (await snapshot()).version;
    const lastSeq = Math.max(0, ...wires.flatMap(w => w.outcomes.map((o: { seq: number }) => o.seq)));
    const opened = wires.length;
    const name = `After ${kind}`;
    await host.page.evaluate(f => { (window as any).__roomFault.frame = f; }, frame);
    const result = await create(name);
    assert.ok(result?.ok && result.returned?.ok, `${kind}: ${JSON.stringify(result)}`);
    await host.page.waitForFunction('window.__roomFault.frame === null', null, { timeout: 5000 });
    assert.equal(await host.eval('return __roomFault.injected'), faults.findIndex(f => f[0] === kind) + 1, `${kind} reached room_exchange`);

    const doc = await awaitServer(`${kind} recovery`, d => named(d, name) > 0);
    await waitStatus('live');
    await pause(1_500); // a second reconnect or resend would show up here
    assert.equal(await status(), 'live', `${kind}: recovered, not stopped`);
    assert.equal(wires.length, opened + 1, `${kind}: one reconnect`);
    const reconnect = wires[opened];
    assert.deepEqual(syncParams(reconnect), { ...origin, after: lastSeq }, `${kind}: same replica, same journal`);
    assert.deepEqual(reconnect.pushes, [lastSeq + 1], `${kind}: the write is sent once, on the reconnect`);
    assert.deepEqual(wires.slice(0, opened).flatMap(w => w.pushes).filter(seq => seq > lastSeq), [], `${kind}: not before it`);
    assert.deepEqual(reconnect.outcomes, [{ status: 'ack', seq: lastSeq + 1, version: before + 1 }]);
    assert.equal((await snapshot()).version, before + 1, `${kind}: applied exactly once`);
    assert.equal(named(doc, name), 1);
    assert.match(await host.eval('return await __iron.save()') as string, new RegExp(name));
  }
  assert.deepEqual(host.errors, [], 'no page errors through both recoveries');

  // The journal write fails: the room stops before it sends what it could not record.
  const head = (await snapshot()).version;
  const sent = wires.reduce((n, w) => n + w.pushes.length, 0);
  const opened = wires.length;
  await host.page.evaluate(() => { (window as any).__failRoomWrite = true; });
  await create('Unjournaled');
  await waitStatus('stopped');
  assert.ok(Number(await host.eval('return __roomWriteFailures')) >= 1, 'writeRoom was attempted and failed');
  const refused = await create('After stop');
  assert.ok(!(refused?.ok && refused.returned?.ok), `a commit after the stop is refused: ${JSON.stringify(refused)}`);
  await pause(2_000);
  assert.equal(await status(), 'stopped');
  assert.equal(wires.reduce((n, w) => n + w.pushes.length, 0), sent, 'nothing unjournaled was pushed');
  assert.equal(wires.length, opened, 'a stopped room does not reconnect');
  const final = await snapshot();
  assert.equal(final.version, head);
  assert.equal(named(final, 'Unjournaled') + named(final, 'After stop'), 0);
  assert.deepEqual(host.errors, [], 'no page errors after journal failure');

  console.log('PASS: malformed and gap frames beside a local write reconnect once with the same replica and send it once; a failed journal write stops the room, refuses commits and sends nothing');
} finally {
  await host.close();
}
