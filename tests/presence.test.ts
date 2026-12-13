// Mission M1: room presence. Ephemeral peers ride the room's websocket beside
// the sync frames but never reach the engine; they are rate-limited,
// heartbeated for late joiners, expire, and belong to one connection only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { LiveRoom } from '../src-ui/runtime/live_room';
import {
  Presence, PRESENCE_HEARTBEAT, PRESENCE_INTERVAL, PRESENCE_TTL,
  type Peer, type PresenceClock, type PresenceState,
} from '../src-ui/runtime/presence';
import { MemoryScopeStorage } from '../src-ui/runtime/scope_storage';
import type { ScopeEngine, ScopeLocks } from '../src-ui/runtime/scopes';

class Clock implements PresenceClock {
  t = 0;
  private n = 0;
  timers = new Map<number, { at: number; run: () => void }>();
  now() { return this.t; }
  setTimeout(run: () => void, ms: number) { this.timers.set(++this.n, { at: this.t + ms, run }); return this.n; }
  clearTimeout(handle: unknown) { this.timers.delete(handle as number); }
  advance(ms: number) {
    const end = this.t + ms;
    for (;;) {
      let next: [number, { at: number; run: () => void }] | undefined;
      for (const entry of this.timers) if (entry[1].at <= end && (!next || entry[1].at < next[1].at)) next = entry;
      if (!next) break;
      this.timers.delete(next[0]);
      this.t = next[1].at;
      next[1].run();
    }
    this.t = end;
  }
}

const state = (cursor: number, selection = ['n1']): PresenceState =>
  ({ selection, view: { composition: 'c1', x: 0, y: 0, zoom: 1 }, cursor: { x: cursor, y: 0 } });
const frame = (client: number, s: PresenceState = state(1)) => JSON.stringify({ type: 'presence', client, ...s });
const empty: PresenceState = { selection: [], view: null, cursor: null };
const sink = (sent: string[]) => (frame: string) => { sent.push(frame); return true; };
const watch = (presence: Presence) => {
  const seen: Peer[][] = [];
  presence.subscribe(peers => seen.push(peers));
  return seen;
};

test('presence is told apart from sync frames by its prefix alone', () => {
  assert.ok(Presence.frame('{"type":"presence","client":2}'));
  assert.ok(Presence.frame('{"type":"leave","client":2}'));
  for (const data of ['hello', '{"type":"presences","client":2}', ' {"type":"presence",', '{"client":2,"type":"presence"}', '[{"type":"presence",}]', 7, null])
    assert.equal(Presence.frame(data), false, String(data));
});

test('nothing is sent and no timer runs until a room opens', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const seen = watch(presence);
  assert.deepEqual(seen, [[]]);
  presence.update(state(1));
  presence.update(state(2));
  assert.equal(clock.timers.size, 0);
  const sent: string[] = [];
  presence.attach('A', 4, sink(sent));
  assert.deepEqual(sent.map(f => JSON.parse(f)), [{ type: 'presence', ...empty }], 'joins without state set outside the room');
});

test('local state survives reconnecting to a room but not moving to another', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const sent: string[] = [];
  presence.attach('A', 4, sink(sent)).close();
  presence.update(state(3));
  presence.attach('A', 5, sink(sent)).close();
  assert.deepEqual(JSON.parse(sent.at(-1)!), { type: 'presence', ...state(3) }, 'reconnecting to A keeps the selection and cursor');
  presence.attach('B', 6, sink(sent));
  assert.deepEqual(JSON.parse(sent.at(-1)!), { type: 'presence', ...empty }, 'B does not see A\'s selection or cursor');
  presence.update(state(4));
  presence.attach('A', 7, sink(sent));
  assert.deepEqual(JSON.parse(sent.at(-1)!), { type: 'presence', ...empty }, 'nor A B\'s');
});

test('a frame a backed-up socket drops is resent with the next update or heartbeat', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const sent: string[] = [];
  let backlog = true;
  presence.update(state(1));
  presence.attach('A', 4, frame => { if (backlog) return false; sent.push(frame); return true; });
  presence.update(state(1));
  clock.advance(PRESENCE_INTERVAL);
  assert.deepEqual(sent, []);
  backlog = false;
  clock.advance(PRESENCE_INTERVAL);
  presence.update(state(1));
  assert.deepEqual(sent.map(f => JSON.parse(f)), [{ type: 'presence', ...state(1) }], 'an unchanged state is retried after a drop');
  backlog = true;
  presence.update(state(2));
  clock.advance(PRESENCE_INTERVAL);
  assert.equal(sent.length, 1);
  backlog = false;
  clock.advance(PRESENCE_HEARTBEAT);
  assert.deepEqual(JSON.parse(sent.at(-1)!), { type: 'presence', ...state(2) }, 'the heartbeat catches up');
});

test('sends at most 15 a second, keeps the latest, skips repeats and heartbeats', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const sent: string[] = [];
  presence.attach('A', 4, sink(sent));
  assert.deepEqual(sent, [], 'no state yet: nothing to announce');
  for (let i = 0; i < 1000; i++) { presence.update(state(i)); clock.advance(1); }
  assert.ok(sent.length <= Math.ceil(1000 / PRESENCE_INTERVAL) + 1, `${sent.length} frames in a second`);
  clock.advance(PRESENCE_INTERVAL);
  assert.equal(JSON.parse(sent.at(-1)!).cursor.x, 999, 'the trailing frame carries the newest state');
  const count = sent.length;
  presence.update(state(999));
  clock.advance(PRESENCE_INTERVAL);
  assert.equal(sent.length, count, 'an unchanged state is not resent');
  clock.advance(PRESENCE_HEARTBEAT);
  assert.equal(sent.length, count + 1);
  assert.equal(sent.at(-1), sent.at(-2), 'the heartbeat repeats the state for late joiners');
  clock.advance(PRESENCE_HEARTBEAT * 3);
  assert.equal(sent.length, count + 4);
});

test('selections are bounded both ways and peers carry only known fields', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const sent: string[] = [];
  const link = presence.attach('A', 4, sink(sent));
  const long = 'x'.repeat(129);
  const ids = [long, ...Array.from({ length: 40 }, (_, i) => 'n' + i)];
  presence.update({ ...state(1), selection: ids });
  const out = JSON.parse(sent[0]);
  assert.deepEqual(out.selection, ids.slice(1, 32), 'at most 32 ids, over-long ids dropped');
  const seen = watch(presence);
  assert.ok(link.receive(JSON.stringify({ type: 'presence', client: 7, selection: ids, view: { composition: 'c1', x: 1, y: 2, zoom: 0 }, cursor: { x: 'a', y: 1 }, extra: 1 })));
  assert.deepEqual(seen.at(-1), [{ client: 7, selection: ids.slice(1, 32), view: null, cursor: null }]);
  link.receive(JSON.stringify({ type: 'presence', client: 7, selection: ['#2', '#2'] }));
  assert.deepEqual(seen.at(-1)?.[0].selection, ['#2']);
  for (const bad of ['{"type":"presence",', '{"type":"presence","client":0}', '{"type":"presence","client":1.5}', frame(4), '{"type":"presence","client":8,"selection":"' + 'x'.repeat(20000) + '"}'])
    assert.ok(link.receive(bad));
  assert.equal(seen.length, 3, 'malformed frames, our own echo and oversized frames are ignored');
});

test('peers expire unheard after the ttl, leave at once, and heartbeats keep them', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const link = presence.attach('A', 4, () => true);
  const seen = watch(presence);
  link.receive(frame(7));
  link.receive(frame(9));
  assert.deepEqual(seen.at(-1)!.map(p => p.client), [7, 9]);
  clock.advance(PRESENCE_HEARTBEAT);
  link.receive(frame(7));
  assert.equal(seen.length, 3, 'a heartbeat with the same state does not notify');
  clock.advance(PRESENCE_TTL - PRESENCE_HEARTBEAT);
  assert.deepEqual(seen.at(-1)!.map(p => p.client), [7], '9 went quiet');
  link.receive(frame(7, state(5)));
  assert.equal(seen.at(-1)![0].cursor!.x, 5);
  assert.ok(link.receive('{"type":"leave","client":7}'));
  assert.deepEqual(seen.at(-1), []);
  assert.equal(clock.timers.size, 0, 'no peers, no state: nothing left running');
  clock.advance(PRESENCE_TTL);
  assert.equal(seen.length, 6);
});

test('a replaced or closed link is isolated: its frames, timers and peers are gone', () => {
  const clock = new Clock();
  const presence = new Presence(clock);
  const seen = watch(presence);
  presence.update(state(1));
  const first: string[] = [], second: string[] = [];
  const old = presence.attach('A', 4, sink(first));
  old.receive(frame(7));
  assert.equal(seen.at(-1)!.length, 1);
  const link = presence.attach('A', 5, sink(second));
  assert.deepEqual(seen.at(-1), [], 'reconnecting forgets the old connection\'s peers');
  assert.equal(second.length, 1, 'and rejoins at once');
  assert.ok(old.receive(frame(7)), 'a stale socket\'s presence is still stripped');
  assert.deepEqual(seen.at(-1), [], 'but not applied');
  old.close();
  link.receive(frame(4));
  assert.deepEqual(seen.at(-1)!.map(p => p.client), [4], 'closing the stale link leaves the new one, where 4 is a peer');
  presence.update(state(2));
  clock.advance(PRESENCE_HEARTBEAT);
  assert.equal(first.length, 1, 'nothing more goes to the old socket');
  link.close();
  assert.deepEqual(seen.at(-1), []);
  assert.equal(clock.timers.size, 0);
  presence.update(state(3));
  assert.equal(clock.timers.size, 0);
});

// The room end to end: a fake socket and engine with the real calls' shapes.
test('a room strips presence from sync, rejoins after reconnect and ignores the old socket', async () => {
  const id = '0' + '1'.repeat(25);
  const globals = ['WebSocket', 'location', 'fetch'].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const);
  const sockets: Socket[] = [];
  class Socket {
    static OPEN = 1;
    readyState = 1;
    bufferedAmount = 0;
    sent: string[] = [];
    onmessage!: (event: { data: string }) => void;
    onclose!: (event: { code: number }) => void;
    constructor() {
      sockets.push(this);
      queueMicrotask(() => {
        this.onmessage({ data: frame(7) });
        this.onmessage({ data: 'hello' });
        this.onmessage({ data: '{"type":"leave","client":7}' });
      });
    }
    send(frame: string) { this.sent.push(frame); }
    close() { if (this.readyState === 1) { this.readyState = 3; this.onclose({ code: 1006 }); } }
  }
  const opened: unknown[][] = [], exchanged: string[][] = [];
  let client = 4;
  const engine: ScopeEngine = {
    save: async () => '',
    call: async (fn, args) => {
      const reply = { version: 1, local: 1, after: 0, outbox: '[]', pending: 0, pushes: [] };
      if (fn === 'room_open') { opened.push(args[2] as string[]); return { ...reply, client: client++ }; }
      if (fn === 'room_exchange') { exchanged.push(args[2] as string[]); return reply; }
      throw new Error(fn);
    },
  };
  const locks: ScopeLocks = { acquire: async () => () => {} };
  let queue: Promise<unknown> = Promise.resolve();
  const serial = <T>(work: () => Promise<T>) => { const next = queue.then(work, work); queue = next.catch(() => {}); return next; };
  const clock = new Clock();
  const presence = new Presence(clock);
  const seen = watch(presence);
  presence.update(state(1));
  const room = new LiveRoom(engine, new MemoryScopeStorage(), serial, () => {}, async () => {}, undefined, presence);
  try {
    for (const [key, value] of Object.entries({ WebSocket: Socket, location: new URL('https://example.test'), fetch: async () => new Response('{}') }))
      Object.defineProperty(globalThis, key, { configurable: true, value });
    assert.equal(clock.timers.size, 0, 'no timers before the room opens');
    assert.deepEqual(await room.join(id, 16, locks, id, 1, async () => {}, () => {}), { client: 4, version: 1 });
    const [socket] = sockets;
    assert.deepEqual(opened, [['hello']], 'presence during the handshake never reaches room_open');
    assert.deepEqual(socket.sent.map(f => JSON.parse(f)), [{ type: 'presence', ...empty }], 'joined after room_open, without the state set before it');
    presence.update(state(1));
    assert.equal(socket.sent.length, 1, 'throttled');
    clock.advance(PRESENCE_INTERVAL);
    assert.deepEqual(JSON.parse(socket.sent[1]), { type: 'presence', ...state(1) });
    assert.deepEqual(seen.at(-1), [], 'peers come from heartbeats after opening, not from the handshake');

    socket.onmessage({ data: frame(7) });
    socket.onmessage({ data: frame(4) });
    await queue;
    assert.deepEqual(seen.at(-1)!.map(p => p.client), [7]);
    assert.deepEqual(exchanged, [], 'presence alone never schedules an exchange');
    socket.onmessage({ data: 'sync' });
    socket.onmessage({ data: frame(9) });
    await queue;
    assert.deepEqual(exchanged, [['sync']]);
    assert.deepEqual(seen.at(-1)!.map(p => p.client), [7, 9]);
    clock.advance(PRESENCE_HEARTBEAT);
    assert.equal(socket.sent.length, 3, 'heartbeat for late joiners');
    socket.bufferedAmount = 64 * 1024 + 1;
    clock.advance(PRESENCE_HEARTBEAT);
    assert.equal(socket.sent.length, 3, 'skipped while the socket is backed up');
    socket.bufferedAmount = 0;

    socket.close();
    assert.equal(room.status, 'offline');
    assert.deepEqual(seen.at(-1), [], 'disconnecting clears peers');
    assert.equal(clock.timers.size, 0, 'and presence timers');
    socket.onmessage({ data: frame(7) });
    assert.deepEqual(seen.at(-1), []);
    presence.update(state(2));
    assert.equal(socket.sent.length, 3, 'nothing sent while offline');

    const deadline = Date.now() + 5000;
    const status = () => room.status;
    while (status() !== 'live' && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 20));
    assert.equal(status(), 'live');
    const next = sockets[1];
    assert.deepEqual(opened.at(-1), ['hello']);
    assert.deepEqual(next.sent.map(f => JSON.parse(f)), [{ type: 'presence', ...state(2) }], 'rejoined the same room with the latest state');
    socket.onmessage({ data: frame(7) });
    assert.deepEqual(seen.at(-1), [], 'the old socket stays isolated');
    next.onmessage({ data: frame(4) });
    assert.deepEqual(seen.at(-1)!.map(p => p.client), [4], 'client 4 is a peer now that this client is 5');
    room.close();
    assert.deepEqual(seen.at(-1), []);
    assert.equal(clock.timers.size, 0);
  } finally {
    room.close();
    for (const [key, descriptor] of globals) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor);
      else Reflect.deleteProperty(globalThis, key);
    }
  }
});
