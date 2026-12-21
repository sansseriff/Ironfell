// plans/specs/scopes.md phase 2: the durable log's segments, compaction, a gap
// in the feed, a replay that fails, and a second tab. The engine is a fake
// with the real calls' shapes (engine-bevy/src/engine_api.rs `scope_open`, `scope_log`,
// `scope_assign`); the Rust side is tests/scopes.rs in iron_document.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  isScopeWritable, ScopeLibrary, Scopes,
  type EngineAccess, type ScopeCommand, type ScopeEngine, type ScopeLocks, type ScopeReply, type ScopeReplyMap, type ScopeState,
} from '../src-ui/runtime/scopes';
import { MemoryScopeStorage } from '../src-ui/runtime/scope_storage';

/** A store: a version, the scope it names, and a horizon-bounded log. */
class FakeEngine implements ScopeEngine {
  version = 0;
  scope: string | null = null;
  horizon = 200;
  log: { version: number; label: string }[] = [];
  opened: { id: string; snapshot: string; log: string[] }[] = [];
  /** Replay fails at this version. */
  failAt = 0;
  pendingFor = 0;
  installed?: () => Promise<void>;

  frozen = false;
  apply(n = 1) {
    if (this.frozen) throw new Error("read-only");
    for (let i = 0; i < n; i++) {
      this.version++;
      this.log.push({ version: this.version, label: `edit ${this.version}` });
      if (this.log.length > this.horizon) this.log.shift();
    }
  }
  async save() {
    return `{"schema": 16,${this.scope ? ` "scope": "${this.scope}",` : ''} "next_ids": {}, "next_rels": {}, "version": ${this.version},\n "nodes": {}}`;
  }
  async command<C extends ScopeCommand>(command: C): Promise<ScopeReply<C>> {
    return this.handle(command) as Promise<ScopeReply<C>>;
  }
  private async handle(command: ScopeCommand): Promise<ScopeReplyMap[ScopeCommand['op']]> {
    switch (command.op) {
      case 'image_assets': return [];
      case 'scope_info': return { schema: 16, scope: this.scope, version: this.version, busy: false, frozen: this.frozen };
      case 'scope_freeze': this.frozen = true; return { frozen: true };
      case 'scope_open': {
        this.frozen = command.read_only;
        const { id, snapshot, log } = command;
        this.opened.push({ id, snapshot, log });
        this.version = Number(/"version": (\d+)/.exec(snapshot)![1]);
        let replayed = 0, skipped = 0, failed: { index: number; message: string } | null = null;
        for (const [index, line] of log.entries()) {
          const t = JSON.parse(line);
          if (t.version <= this.version) { skipped++; continue; }
          if (t.version === this.failAt) { failed = { index, message: 'bad op' }; break; }
          this.version = t.version; replayed++;
        }
        this.scope = id;
        this.log = [];
        this.pendingFor = 1;
        return { version: this.version, replayed, skipped, failed };
      }
      case 'scope_assign': this.scope = command.id || null; return { scope: this.scope };
      case 'scope_template': return { snapshot: `{"schema": 16, "next_ids": {}, "next_rels": {}, "version": ${command.kind === 'demo' ? 30 : 1},\n "nodes": {}}` };
      case 'scope_log': {
        if (this.pendingFor > 0) { this.pendingFor--; return { pending: true }; }
        const since = command.since;
        const base = { pending: false as const, scope: this.scope, version: this.version };
        if (this.version <= since) return { ...base, gap: false, ndjson: '', count: 0 };
        if (!this.log.length || this.log[0].version > since + 1) return { ...base, gap: true, ndjson: '', count: 0 };
        const txs = this.log.filter(t => t.version > since);
        return { ...base, gap: false, ndjson: txs.map(t => JSON.stringify(t) + '\n').join(''), count: txs.length };
      }
      case 'clear_peers': return {};
      default: throw new Error(`unexpected command ${command.op}`);
    }
  }
}

type ScopeHandlers = {
  [K in ScopeCommand['op']]?: (command: Extract<ScopeCommand, { op: K }>) => ScopeReplyMap[K] | Promise<ScopeReplyMap[K]>;
};

function overrideCommands(engine: FakeEngine, handlers: ScopeHandlers) {
  const base = engine.command.bind(engine);
  engine.command = (async <C extends ScopeCommand>(command: C): Promise<ScopeReply<C>> => {
    const handler = handlers[command.op] as ((command: C) => ScopeReply<C> | Promise<ScopeReply<C>>) | undefined;
    return handler ? await handler(command) : base(command);
  }) as ScopeEngine['command'];
}

/** Web Locks across "tabs" sharing one storage. */
function sharedLocks() {
  const held = new Map<string, () => void>();
  const locks = (): ScopeLocks => ({
    async acquire(name, onLost, steal) {
      if (held.has(name) && !steal) return null;
      await held.get(name)?.();
      held.set(name, onLost);
      return () => held.delete(name);
    },
  });
  return locks;
}

const id = (s: Scopes) => s.state().current!.id;

test('a room journals before sending, queues offline and protects unconfirmed work', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const locks = sharedLocks();
  const scopes = new Scopes(engine, storage, locks());
  await scopes.create('empty');
  const local = id(scopes);
  const snapshot = await storage.read(local);
  const globals = ['WebSocket', 'location', 'fetch'].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const);
  let socket!: Socket;
  const order: string[] = [];
  const write = storage.writeRoom.bind(storage);
  storage.writeRoom = async record => {
    await write(record);
    order.push(record.outbox);
  };
  class Socket {
    static OPEN = 1;
    readyState = 1;
    sent: string[] = [];
    onmessage!: (event: { data: string }) => void;
    onclose!: (event: { code: number }) => void;
    constructor() { socket = this; queueMicrotask(() => this.onmessage({ data: 'hello' })); }
    send(frame: string) { order.push('sent'); this.sent.push(frame); }
    close() { if (this.readyState === 1) { this.readyState = 3; this.onclose({ code: 1006 }); } }
  }
  const exchanges: string[][] = [];
  let deferred = false, pending = 0, seen = engine.version, after = 0;
  const queued = '[{"seq":1,"tx":{"id":9007199254740993}}]';
  overrideCommands(engine, {
    room_open({ request }) {
      assert.deepEqual(request.frames, ['hello']);
      assert.deepEqual([request.after, request.outbox], [0, '[]']);
      return { version: seen, client: 5, local: seen, after, outbox: '[]', pending, pushes: [], rejected: 0 };
    },
    room_exchange({ frames }) {
      exchanges.push(frames);
      if (deferred) return { deferred: true };
      if (frames.includes('ack')) { after += pending; pending = 0; }
      const pushes = seen === engine.version ? [] : ['{"id":9007199254740993}'];
      seen = engine.version;
      pending += pushes.length;
      const outbox = Array.from({ length: pending }, (_, index) => queued.slice(1, -1).replace('"seq":1', '"seq":' + (after + index + 1)));
      return { local: seen, version: seen, pushes, pending, rejected: 0, after, outbox: '[' + outbox.join(',') + ']' };
    },
  });
  try {
    for (const [key, value] of Object.entries({ WebSocket: Socket, location: new URL('https://example.test'), fetch: async () => new Response('{}') })) {
      Object.defineProperty(globalThis, key, { configurable: true, value });
    }
    await assert.rejects(scopes.remote().join(local), /replace a local document/);
    assert.equal(await storage.readRoom(local), null);
    await scopes.remote().join(local, engine.version);
    scopes.changed(seen);
    await scopes.exportText();
    assert.equal(exchanges.length, 0);
    engine.apply();
    scopes.changed(engine.version);
    scopes.changed(engine.version);
    await scopes.exportText();
    assert.deepEqual(socket.sent, ['{"id":9007199254740993}']);
    assert.deepEqual(order, ['[]', queued, 'sent']);
    assert.equal((await storage.readRoom(local))?.outbox, queued);
    const nextEngine = new FakeEngine();
    const other = new Scopes(nextEngine, storage, locks());
    await other.create('empty');
    await assert.rejects(other.remote().join(local), /another tab/);
    await assert.rejects(scopes.open(local), /Wait for sync/);
    deferred = true;
    socket.onmessage({ data: 'ack' });
    await scopes.exportText();
    assert.equal(scopes.state().room, 'sending');
    deferred = false;
    await scopes.flush();
    assert.deepEqual(exchanges.slice(-2), [['ack'], ['ack']]);
    assert.equal(scopes.state().room, 'live');
    assert.equal(socket.sent.length, 1);
    deferred = true;
    await assert.rejects(scopes.open(local), /Wait for sync/);
    assert.equal(scopes.state().room, 'sending');
    deferred = false;
    await scopes.flush();
    assert.equal(scopes.state().room, 'live');
    assert.equal((await storage.readRoom(local))?.after, 1);
    socket.close();
    assert.equal(scopes.state().room, 'offline');
    engine.apply();
    scopes.changed(engine.version);
    await scopes.flush();
    assert.match((await storage.readRoom(local))!.outbox, /"seq":2/);
    assert.equal(socket.sent.length, 1);
    const beforeFailure = await storage.read(local);
    storage.writeRoom = async () => { throw new Error('quota'); };
    engine.apply();
    scopes.changed(engine.version);
    await scopes.flush();
    assert.equal(scopes.state().room, 'stopped');
    await assert.rejects(scopes.close(), /duplicate/);
    assert.equal(scopes.canRestart(), false);
    const create = storage.create.bind(storage);
    storage.create = async () => { throw new Error('quota'); };
    await assert.rejects(scopes.duplicate(), /quota/);
    assert.equal(scopes.state().room, 'stopped');
    storage.create = create;
    await scopes.duplicate();
    assert.equal(scopes.canRestart(), true);
    assert.notEqual(id(scopes), local);
    assert.equal(scopes.state().room, undefined);
    const cached = (await storage.read(local))!;
    assert.equal(cached.meta.remote, true);
    assert.equal(cached.meta.id, snapshot!.meta.id);
    assert.deepEqual(cached, beforeFailure, 'a stopped store never replaces the recovery cache');
    assert.equal((await storage.read(id(scopes)))!.version, seen, 'the explicit rescue copy includes the unsent edit');

    storage.writeRoom = write;
    const saved = (await storage.readRoom(local))!;
    const baseNext = nextEngine.command.bind(nextEngine);
    overrideCommands(nextEngine, {
      room_open({ request }) {
        assert.deepEqual([request.after, request.outbox], [saved.after, saved.outbox]);
        nextEngine.scope = local;
        return { client: 6, version: 8, local: 9, pending: 1, rejected: 0, after: 1, outbox: saved.outbox, pushes: ['resume'] };
      },
      room_exchange: () => ({ local: 9, version: 8, pending: 0, rejected: 0, after: 2, outbox: '[]', pushes: [] }),
    });
    await other.remote().join(local);
    assert.deepEqual(socket.sent, ['resume']);
    assert.equal(other.state().room, 'sending');
    socket.onmessage({ data: 'ack' });
    await other.flush();
    assert.deepEqual(await storage.readRoom(local), { ...saved, after: 2, outbox: '[]' });
    // A rewind that fails, then a terminal reconnect, must never become a rescue snapshot.
    nextEngine.command = baseNext;
    overrideCommands(nextEngine, {
      room_exchange: () => ({ reload: true, local: 9, after: saved.after, outbox: saved.outbox }),
    });
    Object.defineProperty(globalThis, 'fetch', { configurable: true, value: async () => new Response(null, { status: 404 }) });
    socket.onmessage({ data: 'failed replay' });
    await other.flush();
    assert.equal(other.state().room, 'recovering');
    await assert.rejects(other.exportFile(), /finish recovery/);
    for (let i = 0; i < 60 && other.state().room !== 'stopped'; i++)
      await new Promise(resolve => setTimeout(resolve, 50));
    assert.equal(other.state().room, 'stopped');
    await assert.rejects(other.duplicate(), /finish recovery/);
    await assert.rejects(other.exportFile(), /finish recovery/);
    assert.deepEqual(await storage.readRoom(local), saved);
  } finally {
    for (const [key, descriptor] of globals) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor);
      else Reflect.deleteProperty(globalThis, key);
    }
  }
});

test('a new page makes a scope of the demo, and edits go to the log one segment per batch', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  engine.apply(3); // the demo
  const scopes = new Scopes(engine, storage, null);
  let prepared = false;
  assert.equal(await scopes.boot(async () => { prepared = true; engine.apply(1); }), 'created');
  assert.ok(prepared, 'the showcase runs before the scope is made');
  assert.match(id(scopes), /^[0-9A-HJKMNP-TV-Z]{26}$/);
  assert.equal(engine.scope, id(scopes));
  assert.deepEqual(storage.snapshots(id(scopes)), [4]);

  engine.apply(2); await scopes.flush();
  engine.apply(1); await scopes.flush();
  await scopes.flush(); // nothing new: no empty segment
  assert.deepEqual(storage.segments(id(scopes)), [5, 7]);

  // A reload opens it: the snapshot, then every logged transaction.
  const next = new FakeEngine();
  const reopened = new Scopes(next, storage, null);
  assert.equal(await reopened.boot(async () => assert.fail('an opened scope adds no showcase')), 'opened');
  assert.equal(next.opened[0].id, id(scopes));
  assert.deepEqual(next.opened[0].log.map(l => JSON.parse(l).version), [5, 6, 7]);
  assert.equal(next.version, 7);
});

test('the log is folded into a snapshot past a threshold and when the feed has a gap', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  scopes.compactAt = { transactions: 5, bytes: 1e9 };
  await scopes.boot(async () => {});
  const sid = id(scopes);

  engine.apply(3); await scopes.flush();
  assert.deepEqual(storage.segments(sid), [1]);
  engine.apply(3); await scopes.flush();
  assert.deepEqual(storage.segments(sid), [], 'six logged: compacted');
  assert.deepEqual(storage.snapshots(sid), [6]);

  // More than the horizon between two flushes: the feed cannot supply the
  // oldest, so the snapshot takes their place.
  engine.apply(250); await scopes.flush();
  assert.deepEqual(storage.snapshots(sid), [256]);
  assert.deepEqual(storage.segments(sid), []);
  engine.apply(1); await scopes.flush();
  assert.deepEqual(storage.segments(sid), [257], 'and the feed resumes after it');
});

test('a plain load replaces the open scope\'s contents with a new snapshot', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  await scopes.boot(async () => {});
  const sid = id(scopes);
  engine.apply(2); await scopes.flush();
  // `__iron.load(text)`: another document, with no scope.
  engine.scope = null; engine.version = 40; engine.log = [];
  await scopes.flush();
  assert.equal(engine.scope, sid, 'it is given this scope');
  assert.deepEqual(storage.snapshots(sid), [40]);
  assert.deepEqual(storage.segments(sid), []);
});

test('a transaction that fails to replay keeps what loaded and sets the rest aside', async () => {
  const storage = new MemoryScopeStorage();
  const first = new FakeEngine();
  const scopes = new Scopes(first, storage, null);
  await scopes.boot(async () => {});
  const sid = id(scopes);
  first.apply(2); await scopes.flush();
  first.apply(2); await scopes.flush();

  const next = new FakeEngine();
  next.failAt = 3;
  const reopened = new Scopes(next, storage, null);
  await reopened.boot(async () => {});
  assert.equal(next.version, 2);
  assert.match(reopened.state().notice, /could not be restored/);
  assert.equal(storage.broken(sid), 1);
  assert.deepEqual(storage.segments(sid), []);
  assert.deepEqual(storage.snapshots(sid), [2], 'what loaded is the new snapshot');
});

test('a second tab opens the scope read-only, writes nothing, and can take it over', async () => {
  const storage = new MemoryScopeStorage();
  const locks = sharedLocks();
  const a = new FakeEngine();
  const tabA = new Scopes(a, storage, locks());
  await tabA.boot(async () => {});
  const sid = id(tabA);

  const b = new FakeEngine();
  const tabB = new Scopes(b, storage, locks());
  assert.equal(await tabB.boot(async () => {}), 'opened');
  assert.ok(tabB.state().readOnly);
  assert.throws(() => b.apply(3), /read-only/); await tabB.flush();
  assert.deepEqual(storage.segments(sid), [], 'the read-only tab wrote nothing');

  a.apply(2); await tabA.flush();
  assert.deepEqual(storage.segments(sid), [1]);

  // "Open here instead": B takes the lock, reopens from storage (A's writes
  // included), and A becomes read-only.
  a.apply(); // committed inside the batching window
  await tabB.takeOver();
  assert.ok(!tabB.state().readOnly);
  assert.ok(tabA.state().readOnly);
  assert.equal(b.version, 3);
  assert.throws(() => a.apply(), /read-only/); await tabA.flush();
  b.apply(1); await tabB.flush();
  assert.deepEqual(storage.segments(sid), [1, 3, 4]);
});

test('an engine restart writes nothing until the scope is reopened', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  await scopes.boot(async () => {});
  const sid = id(scopes);
  engine.apply(2); await scopes.flush();

  // The new engine holds the demo, unnamed.
  scopes.pause();
  engine.scope = null; engine.version = 9; engine.log = [];
  await scopes.flush();
  assert.deepEqual(storage.snapshots(sid), [0], 'the demo did not overwrite the scope');
  await scopes.reopen();
  assert.equal(engine.version, 2);
  assert.equal(engine.scope, sid);
});

test('opening a saved file makes a new scope and leaves the old one compacted', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  await scopes.boot(async () => {});
  const old = id(scopes);
  engine.apply(2); scopes.changed(engine.version);
  await scopes.importText('{"schema": 8, "next_ids": {}, "next_rels": {}, "version": 12,\n "nodes": {}}', 'imported');
  assert.notEqual(id(scopes), old);
  assert.equal(scopes.state().current!.name, 'imported');
  assert.deepEqual(storage.snapshots(old), [2], 'the edits before the switch were kept');
  assert.deepEqual(storage.snapshots(id(scopes)), [12]);
  assert.equal(await storage.last(), id(scopes));
});

test('the scope menu: new, rename, open, duplicate, export, delete', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  await scopes.boot(async () => {});
  const first = id(scopes);
  engine.apply(2); scopes.changed(engine.version);

  await scopes.create('empty');
  const blank = id(scopes);
  assert.notEqual(blank, first);
  assert.equal(scopes.state().current!.name, 'Untitled');
  assert.equal(engine.version, 1, 'the empty template is open');
  assert.deepEqual(storage.snapshots(first), [2], 'switching wrote the first scope');

  await scopes.rename('  Notes  ');
  assert.equal((await storage.list()).find(m => m.id === blank)!.name, 'Notes');

  await scopes.open(first);
  assert.equal(id(scopes), first);
  assert.equal(engine.version, 2);
  assert.equal(await storage.last(), first, 'boot opens it next time');

  engine.apply(1);
  await scopes.duplicate();
  const copy = id(scopes);
  assert.equal(scopes.state().current!.name, 'Demo copy');
  assert.deepEqual(storage.snapshots(copy), [3], 'the copy has the unsaved edit');
  assert.deepEqual(storage.snapshots(first), [3], 'and so does the original');

  const out = await scopes.exportText();
  assert.equal(out.name, 'Demo copy');
  assert.match(out.text, /"version": 3/);

  const listed = await scopes.list();
  assert.equal(listed.length, 3);
  assert.ok(listed.every(m => m.bytes > 0));

  await scopes.remove(blank);
  assert.equal((await storage.list()).length, 2, 'another scope deleted');
  assert.equal(id(scopes), copy, 'the open one stays open');

  await scopes.remove(copy);
  assert.equal(id(scopes), first, 'deleting the open one opens the most recent other');
  await scopes.remove(first);
  assert.equal(scopes.state().current!.name, 'Untitled', 'none left: a new empty one');
  assert.equal((await storage.list()).length, 1);
});

test('a scope open in another tab cannot be deleted from here', async () => {
  const storage = new MemoryScopeStorage();
  const locks = sharedLocks();
  const tabA = new Scopes(new FakeEngine(), storage, locks());
  await tabA.boot(async () => {});
  const a = id(tabA);
  const tabB = new Scopes(new FakeEngine(), storage, locks());
  await tabB.boot(async () => {});
  await tabB.create('demo');
  await assert.rejects(tabB.remove(a), /another tab/);
  assert.ok(await storage.read(a), 'still there');
});

test('the app opens the scope its URL names, a new one, or says the scope is missing', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const first = new Scopes(engine, storage, null);
  assert.equal(await first.boot(async () => {}, { create: 'empty' }), 'created');
  const a = id(first);
  await first.close();
  assert.equal(first.state().current, null, 'closed: back to the scopes page');
  const second = new Scopes(engine, storage, null);
  assert.equal(await second.boot(async () => {}, { create: 'demo' }), 'created');
  const b = id(second);
  assert.notEqual(a, b);
  const third = new Scopes(new FakeEngine(), storage, null);
  assert.equal(await third.boot(async () => {}, { open: a }), 'opened');
  assert.equal(id(third), a, 'the named scope, not the last one');
  const fourth = new Scopes(new FakeEngine(), storage, null);
  assert.equal(await fourth.boot(async () => {}, { open: 'NOSUCHSCOPE' }), 'missing');
  assert.equal(fourth.state().current, null);
});

test('the library manages storage and the editor duplicates after replay', async () => {
  const storage = new MemoryScopeStorage();
  const locks = sharedLocks();
  const engine = new FakeEngine();
  engine.apply(3);
  const app = new Scopes(engine, storage, locks());
  await app.boot(async () => {});
  const a = id(app);
  engine.apply(2);
  await app.flush(); // two transactions in the log, past the snapshot
  const library = new ScopeLibrary(storage, locks());
  assert.deepEqual((await library.list()).map(m => m.name), ['Demo']);
  assert.equal(await library.busy(a), true, 'the app holds it');
  await assert.rejects(library.remove(a), /another tab/);
  const next = new FakeEngine();
  const reopened = new Scopes(next, storage, locks());
  await reopened.boot(async () => {}, { open: a });
  await reopened.duplicate();
  const copy = id(reopened);
  assert.notEqual(copy, a);
  assert.equal(next.version, 5, 'the copy includes edits from the log');
  assert.equal((await storage.read(copy))!.log.length, 0);
  await reopened.close();

  await reopened.importFile(await new FakeEngine().save(), 'Imported');
  const imported = id(reopened);
  await library.rename(imported, '  Notes ');
  assert.equal((await library.list()).find(m => m.id === imported)!.name, 'Notes');
  await assert.rejects(reopened.importFile('not json', 'x'), /Invalid snapshot JSON/);

  await app.close();
  assert.equal(await library.busy(a), false, 'closing gives the lock back');
  await library.remove(a);
  assert.deepEqual((await library.list()).map(m => m.name).sort(), ['Demo copy', 'Notes']);
});

test('an offline cache cannot silently omit a journaled edit from any copy', async () => {
  const storage = new MemoryScopeStorage();
  const app = new Scopes(new FakeEngine(), storage, null);
  await app.create('empty');
  const scope = id(app);
  await app.close();
  await storage.writeMeta({ ...(await storage.read(scope))!.meta, remote: true });
  const record = { scope, schema: 16, replica: '2'.repeat(32), after: 0, outbox: '[{"seq":1}]' };
  await storage.writeRoom(record);
  await app.boot(async () => {}, { open: scope });
  await assert.rejects(app.duplicate(), /pending edits/);
  await assert.rejects(app.exportFile(), /pending edits/);
  await assert.rejects(app.exportText(), /pending edits/);
  assert.deepEqual(await storage.readRoom(scope), record);
  assert.equal((await storage.list()).length, 1);
  await app.close();
  const library = new ScopeLibrary(storage, null);
  await assert.rejects(library.remove(scope), /unconfirmed/);
  const before = await library.pendingDiscard(scope);
  await storage.writeRoom({ ...record, outbox: '[{"seq":1},{"seq":2}]' });
  await assert.rejects(library.remove(scope, before), /unconfirmed/);
  await library.remove(scope, await library.pendingDiscard(scope));
  assert.equal((await storage.list()).length, 0);
});

test('an installed engine can withhold editing even when the tab owns the lock', async () => {
  const engine = new FakeEngine();
  const base = engine.command.bind(engine);
  overrideCommands(engine, {
    async scope_open(command) {
      const reply = await base(command);
      engine.frozen = true;
      return reply;
    },
  });
  const app = new Scopes(engine, new MemoryScopeStorage(), sharedLocks()());
  await app.create('empty');
  assert.equal(app.state().readOnly, true);
  await assert.rejects(app.putAsset(new Uint8Array()), /writable/);
  await app.close();
});

test('typed scope/room commands and replies reject non-scope ops and narrow discriminated replies', async () => {
  const engine = new FakeEngine();
  const info = await engine.command({ op: 'scope_info' });
  assert.equal(typeof info.frozen, 'boolean');
  assert.equal(typeof info.busy, 'boolean');
  const log = await engine.command({ op: 'scope_log', since: 0 });
  if (!log.pending) assert.equal(log.count, 0);
  const assets: string[] = await engine.command({ op: 'image_assets', snapshot: '{}' });
  assert.deepEqual(assets, []);
  const checkTypes = (typed: ScopeEngine) => {
    // @ts-expect-error Non-scope commands cannot cross ScopeEngine.
    void typed.command({ op: 'demo' });
    // @ts-expect-error Wrong argument type for scope_log.
    void typed.command({ op: 'scope_log', since: '0' });
    // @ts-expect-error room_open requires the full request payload.
    void typed.command({ op: 'room_open', request: { id: 'x' } });
  };
  void checkTypes;
});

test('isScopeWritable truth table agrees across scope, lock, engine, pause and room states', () => {
  const bools = [false, true] as const;
  const accesses: EngineAccess[] = ['unconfirmed', 'writable', 'frozen'];
  const cases: {
    hasScope: boolean; remote: boolean; paused: boolean; ownsLock: boolean;
    engineAccess: EngineAccess; roomWritable: boolean; expected: boolean;
  }[] = [];
  for (const hasScope of bools) {
    for (const remote of bools) {
      for (const paused of bools) {
        for (const ownsLock of bools) {
          for (const engineAccess of accesses) {
            for (const roomWritable of bools) {
              const expected = hasScope && !paused && ownsLock && engineAccess === 'writable' && (!remote || roomWritable);
              cases.push({ hasScope, remote, paused, ownsLock, engineAccess, roomWritable, expected });
            }
          }
        }
      }
    }
  }
  assert.equal(cases.length, 96);
  assert.equal(cases.filter(c => c.expected).length, 3, 'only local writable (room t/f) and remote writable (room t) permit edits');
  for (const c of cases) {
    assert.equal(
      isScopeWritable(c),
      c.expected,
      `mismatch for ${JSON.stringify(c)}`,
    );
  }
});

function installRoomGlobals(fetchImpl: () => Promise<Response>) {
  const globals = ['WebSocket', 'location', 'fetch'].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const);
  let lastSocket!: MockRoomSocket;
  class MockRoomSocket {
    static OPEN = 1;
    readyState = 1;
    sent: string[] = [];
    onmessage!: (event: { data: string }) => void;
    onclose!: (event: { code: number }) => void;
    constructor() {
      lastSocket = this;
      queueMicrotask(() => this.onmessage?.({ data: 'hello' }));
    }
    send(frame: string) { this.sent.push(frame); }
    close() { if (this.readyState === 1) { this.readyState = 3; this.onclose?.({ code: 1006 }); } }
  }
  for (const [key, value] of Object.entries({ WebSocket: MockRoomSocket, location: new URL('https://example.test'), fetch: fetchImpl })) {
    Object.defineProperty(globalThis, key, { configurable: true, value });
  }
  return {
    socket: () => lastSocket,
    setFetch(next: () => Promise<Response>) {
      Object.defineProperty(globalThis, 'fetch', { configurable: true, value: next });
    },
    restore() {
      for (const [key, descriptor] of globals) {
        if (descriptor) Object.defineProperty(globalThis, key, descriptor);
        else Reflect.deleteProperty(globalThis, key);
      }
    },
  };
}

test('failed handoff freezes holder, refuses second transfer, and permits rescue duplication', async () => {
  const storage = new MemoryScopeStorage();
  const held = new Map<string, () => Promise<void> | void>();
  const makeLocks = (): ScopeLocks => ({
    async acquire(name, onLost, steal) {
      if (held.has(name) && !steal) return null;
      await held.get(name)?.();
      if (held.has(name)) return null; // cooperative handoff refused
      held.set(name, onLost);
      return () => { held.delete(name); };
    },
  });
  const a = new FakeEngine();
  const tabA = new Scopes(a, storage, makeLocks());
  await tabA.boot(async () => {});
  const sid = id(tabA);

  const b = new FakeEngine();
  const tabB = new Scopes(b, storage, makeLocks());
  await tabB.boot(async () => {}, { open: sid });
  assert.equal(tabB.state().readOnly, true);

  a.apply(1);
  const append = storage.append.bind(storage);
  storage.append = async () => { throw new Error('disk full'); };

  await tabB.takeOver();
  assert.equal(tabA.state().readOnly, true, 'holder freezes after failed handoff');
  assert.equal(a.frozen, true);
  assert.match(tabA.state().notice, /Transfer failed/);
  assert.equal(tabB.state().readOnly, true, 'challenger does not become writable when handoff fails');
  await assert.rejects(tabA.putAsset(new Uint8Array([1])), /No writable scope/);
  await assert.rejects(tabA.remove(sid), /read-only/);

  // A second takeover attempt sees the prior failed save and still refuses transfer.
  storage.append = append;
  await tabB.takeOver();
  assert.match(tabA.state().notice, /previous save failed/);
  assert.equal(tabB.state().readOnly, true);

  // Holder can still duplicate to rescue its unsaved edit into a new writable scope.
  await tabA.duplicate();
  assert.notEqual(id(tabA), sid);
  assert.equal(tabA.state().readOnly, false);
  assert.equal(a.version, 1);
});

test('remote room takeover, cached fallback, and read-only duplication agree on writability', async () => {
  const storage = new MemoryScopeStorage();
  const locks = sharedLocks();
  const env = installRoomGlobals(async () => new Response('{}'));
  const wireRoom = (engine: FakeEngine, scopeId: string) => {
    overrideCommands(engine, {
      room_open() {
        engine.scope = scopeId;
        engine.frozen = false;
        return { client: 1, version: engine.version, local: engine.version, pending: 0, rejected: 0, after: 0, outbox: '[]', pushes: [] };
      },
      room_exchange() {
        return { local: engine.version, version: engine.version, pending: 0, rejected: 0, after: 0, outbox: '[]', pushes: [] };
      },
    });
  };
  try {
    const a = new FakeEngine();
    const tabA = new Scopes(a, storage, locks());
    await tabA.create('empty');
    const sid = id(tabA);
    wireRoom(a, sid);
    await tabA.remote().join(sid, a.version);
    assert.equal(tabA.state().room, 'live');
    assert.equal(tabA.state().readOnly, false);

    // Tab B opens the same remote scope read-only without lock: not 'cached', so takeover is offered.
    const b = new FakeEngine();
    wireRoom(b, sid);
    const tabB = new Scopes(b, storage, locks());
    await tabB.boot(async () => {}, { open: sid });
    assert.equal(tabB.state().readOnly, true);
    assert.equal(tabB.state().room, undefined);

    // Tab B takes over the synced room from Tab A.
    await tabB.takeOver();
    assert.equal(tabA.state().readOnly, true);
    assert.equal(tabA.state().room, undefined);
    assert.equal(a.frozen, true);
    assert.equal(tabB.state().readOnly, false);
    assert.equal(tabB.state().room, 'live');

    // Tab A takes over while server is unreachable -> cached read-only copy, then duplicates into writable local scope.
    env.setFetch(async () => new Response(null, { status: 503 }));
    await tabA.takeOver();
    assert.equal(tabB.state().readOnly, true);
    assert.equal(tabB.state().room, undefined);
    assert.equal(tabA.state().readOnly, true);
    assert.equal(tabA.state().room, 'cached');
    await assert.rejects(tabA.putAsset(new Uint8Array([1])), /No writable scope/);

    await tabA.duplicate();
    assert.notEqual(id(tabA), sid);
    assert.equal(tabA.state().room, undefined);
    assert.equal(tabA.state().readOnly, false);
    await tabA.close();
  } finally {
    env.restore();
  }
});

test('room recovery keeps readOnly until reconnect installation confirms an unfrozen engine', async () => {
  const storage = new MemoryScopeStorage();
  const locks = sharedLocks();
  const env = installRoomGlobals(async () => new Response('{}'));
  const engine = new FakeEngine();
  let freezeOnNextOpen = true;
  try {
    const scopes = new Scopes(engine, storage, locks());
    await scopes.create('empty');
    const sid = id(scopes);
    let reloadOnce = true;
    overrideCommands(engine, {
      room_open() {
        engine.scope = sid;
        engine.frozen = freezeOnNextOpen;
        return { client: 2, version: engine.version, local: engine.version, pending: 0, rejected: 0, after: 0, outbox: '[]', pushes: [] };
      },
      room_exchange() {
        if (reloadOnce) {
          reloadOnce = false;
          engine.frozen = true;
          return { reload: true, local: engine.version, after: 0, outbox: '[]' };
        }
        return { local: engine.version, version: engine.version, pending: 0, rejected: 0, after: 0, outbox: '[]', pushes: [] };
      },
    });

    // Initial open unfrozen.
    freezeOnNextOpen = false;
    await scopes.remote().join(sid, engine.version);
    assert.equal(scopes.state().room, 'live');
    assert.equal(scopes.state().readOnly, false);

    // Trigger recovery: immediately readOnly and cannot capture or write.
    const statesDuringRecovery: ScopeState[] = [];
    scopes.onChange = state => statesDuringRecovery.push(state);
    freezeOnNextOpen = true;
    let releaseInstall!: () => void;
    let installWaiting!: () => void;
    const waiting = new Promise<void>(resolve => { installWaiting = resolve; });
    engine.installed = () => {
      installWaiting();
      return new Promise<void>(resolve => { releaseInstall = resolve; });
    };

    env.socket().onmessage({ data: 'gap' });
    await scopes.flush();
    assert.equal(scopes.state().room, 'recovering');
    assert.equal(scopes.state().readOnly, true);
    await assert.rejects(scopes.putAsset(new Uint8Array([1])), /No writable scope/);
    await assert.rejects(scopes.duplicate(), /finish recovery/);

    // Wait for reconnect to reach confirmInstallation (after commit set room === 'live').
    await waiting;
    assert.equal(scopes.state().room, 'live');
    assert.equal(scopes.state().readOnly, true, 'socket becoming live cannot grant editing before confirmInstallation');

    // Reconnect installed a frozen engine -> stays readOnly even after installation completes.
    releaseInstall();
    for (let i = 0; i < 20 && !statesDuringRecovery.some(s => s.room === 'live'); i++) {
      await new Promise(resolve => setTimeout(resolve, 10));
    }
    await scopes.flush();
    assert.equal(scopes.state().room, 'live');
    assert.equal(scopes.state().readOnly, true, 'frozen engine withholds editing after reconnect');
    await assert.rejects(scopes.putAsset(new Uint8Array([2])), /No writable scope/);

    // Second recovery onto an unfrozen engine restores writability only after confirmInstallation.
    reloadOnce = true;
    freezeOnNextOpen = false;
    engine.installed = async () => {};
    env.socket().onmessage({ data: 'gap2' });
    await scopes.flush();
    assert.equal(scopes.state().room, 'recovering');
    assert.equal(scopes.state().readOnly, true);
    for (let i = 0; i < 60 && scopes.state().readOnly; i++) {
      await new Promise(resolve => setTimeout(resolve, 50));
    }
    assert.equal(scopes.state().room, 'live');
    assert.equal(scopes.state().readOnly, false);
    await scopes.close();
  } finally {
    env.restore();
  }
});

test('pause/reopen invalidates stale ownership writes on the same scope ID and reflects engine freeze', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, null);
  await scopes.create('empty');
  const sid = id(scopes);
  assert.equal(scopes.state().readOnly, false);

  // Pause makes the open scope immediately non-writable and invalidates queued writes.
  let writeStarted!: () => void;
  const started = new Promise<void>(resolve => { writeStarted = resolve; });
  let releaseWrite!: () => void;
  const origWriteWorkspace = storage.writeWorkspace.bind(storage);
  let workspaceWrites = 0;
  storage.writeWorkspace = async (scopeId, json) => {
    workspaceWrites++;
    if (workspaceWrites === 1) {
      writeStarted();
      await new Promise<void>(resolve => { releaseWrite = resolve; });
    }
    await origWriteWorkspace(scopeId, json);
  };
  const first = scopes.saveWorkspace('{"v":1}');
  await started;
  const stale = scopes.saveChats(sid, '[{"stale":true}]');
  scopes.pause();
  assert.equal(scopes.state().readOnly, true);
  await assert.rejects(scopes.putAsset(new Uint8Array([1])), /No writable scope/);
  releaseWrite();
  await first;

  // Reopen the SAME scope ID onto an engine that withholds editing -> stays readOnly.
  const base = engine.command.bind(engine);
  overrideCommands(engine, {
    async scope_open(command) {
      const reply = await base(command);
      engine.frozen = true;
      return reply;
    },
  });
  await scopes.reopen();
  await stale;
  assert.equal(scopes.state().readOnly, true);
  assert.equal(await storage.readChats(sid), null, 'queued write from prior generation cannot land after reinstall');
  await assert.rejects(scopes.putAsset(new Uint8Array([2])), /No writable scope/);

  // Reopen again onto a writable engine -> writable again.
  scopes.pause();
  engine.command = base;
  await scopes.reopen();
  assert.equal(scopes.state().readOnly, false);
  await scopes.saveChats(sid, '[{"fresh":true}]');
  assert.equal(await storage.readChats(sid), '[{"fresh":true}]');
});

test('duplicating never emits readOnly=false before installation confirms an unfrozen engine', async () => {
  const storage = new MemoryScopeStorage();
  const engine = new FakeEngine();
  const scopes = new Scopes(engine, storage, sharedLocks()());
  await scopes.create('empty');

  const base = engine.command.bind(engine);
  overrideCommands(engine, {
    async scope_open(command) {
      const reply = await base(command);
      engine.frozen = true;
      return reply;
    },
  });
  const observed: boolean[] = [];
  scopes.onChange = state => observed.push(state.readOnly);
  await scopes.duplicate();
  assert.equal(scopes.state().readOnly, true);
  assert.ok(observed.every(v => v === true), `expected no false readOnly emission before confirmInstallation, saw ${JSON.stringify(observed)}`);
  await scopes.close();
});

test('detached execution persists only its locked target and preserves last-open', async () => {
  const storage = new MemoryScopeStorage(), locks = sharedLocks();
  const editor = new Scopes(new FakeEngine(), storage, locks());
  await editor.create('empty');
  const target = id(editor);
  await editor.create('empty');
  const visible = id(editor);
  const engine = new FakeEngine();
  const agent = new Scopes(engine, storage, locks());
  const read = storage.read.bind(storage);
  storage.read = async key => {
    assert.equal(await locks().acquire('iron-scope-' + key, () => {}), null);
    return read(key);
  };
  await assert.rejects(agent.withDocument(visible, async () => assert.fail()), /already open/);
  await agent.withDocument(target, async () => { engine.apply(3); });
  assert.equal(await storage.last(), visible);
  assert.equal(id(editor), visible);
  storage.read = read;
  await editor.open(target);
  assert.equal(editor.state().readOnly, false);
  assert.equal(JSON.parse((await read(target))!.snapshot).version, 4);
  await editor.close();
});
