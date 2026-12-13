// Durable room outboxes (`iron/scopes/<scope>/log/pending.json`, scope_storage.ts):
// the record round-trips with its outbox kept as an opaque string (u64 seqs
// survive), corruption and failed writes fail closed (a read throws rather
// than answering "no outbox", and a failed write leaves the earlier record),
// and the replica log follows the scope lifecycle.
import { describe, expect, test } from 'bun:test';
import {
  MemoryScopeStorage, newScopeId, OpfsScopeStorage, type RoomOutbox, type ScopeStorage,
} from '../src-ui/runtime/scope_storage';

function domErr(name: string, message: string): Error {
  return Object.assign(new Error(message), { name });
}

// ---- a minimal OPFS: writables commit on close, like the real swap file ----

class FakeFile {
  readonly kind = 'file' as const;
  bytes = new Uint8Array(0);
  aborts = 0;
  constructor(readonly name: string, private fs: FakeOpfs) {}
  async getFile(): Promise<File> {
    if (this.fs.unreadable) throw domErr('NotReadableError', 'unreadable');
    const snap = new Uint8Array(this.bytes);
    return {
      size: snap.byteLength,
      arrayBuffer: async () => snap.buffer,
      text: async () => new TextDecoder().decode(snap),
    } as unknown as File;
  }
  async createWritable(): Promise<FileSystemWritableFileStream> {
    const fs = this.fs;
    if (fs.fail === 'createWritable') { fs.fail = null; throw domErr('NoModificationAllowedError', 'locked'); }
    let staged = new Uint8Array(0);
    return {
      write: async (data: string) => {
        if (fs.fail === 'write') { fs.fail = null; throw domErr('QuotaExceededError', 'disk full'); }
        staged = new TextEncoder().encode(data);
      },
      close: async () => {
        if (fs.fail === 'close') { fs.fail = null; throw domErr('QuotaExceededError', 'disk full on close'); }
        this.bytes = staged;
      },
      abort: async () => { this.aborts++; },
    } as unknown as FileSystemWritableFileStream;
  }
}

class FakeDir {
  readonly kind = 'directory' as const;
  readonly children = new Map<string, FakeDir | FakeFile>();
  constructor(readonly name: string, private fs: FakeOpfs) {}
  private check(name: string) {
    this.fs.lookups.push(name);
    if (!name || name === '.' || name === '..' || name.includes('/') || name.includes('\\')) throw new TypeError(`invalid name ${name}`);
  }
  async getDirectoryHandle(name: string, opts?: { create?: boolean }) {
    this.check(name);
    const cur = this.children.get(name);
    if (cur) {
      if (cur.kind !== 'directory') throw domErr('TypeMismatchError', `${name} is a file`);
      return cur as unknown as FileSystemDirectoryHandle;
    }
    if (!opts?.create) throw domErr('NotFoundError', `${name} not found`);
    const dir = new FakeDir(name, this.fs);
    this.children.set(name, dir);
    return dir as unknown as FileSystemDirectoryHandle;
  }
  async getFileHandle(name: string, opts?: { create?: boolean }) {
    this.check(name);
    const cur = this.children.get(name);
    if (cur) {
      if (cur.kind !== 'file') throw domErr('TypeMismatchError', `${name} is a directory`);
      return cur as unknown as FileSystemFileHandle;
    }
    if (!opts?.create) throw domErr('NotFoundError', `${name} not found`);
    const file = new FakeFile(name, this.fs);
    this.children.set(name, file);
    return file as unknown as FileSystemFileHandle;
  }
  async removeEntry(name: string, opts?: { recursive?: boolean }) {
    const cur = this.children.get(name);
    if (!cur) throw domErr('NotFoundError', `${name} not found`);
    if (cur.kind === 'directory' && cur.children.size > 0 && !opts?.recursive) throw domErr('InvalidModificationError', 'not empty');
    this.children.delete(name);
  }
  async *entries(): AsyncIterableIterator<[string, FileSystemHandle]> {
    for (const [k, v] of this.children) yield [k, v as unknown as FileSystemHandle];
  }
}

class FakeOpfs {
  readonly root = new FakeDir('', this);
  readonly lookups: string[] = [];
  fail: 'createWritable' | 'write' | 'close' | null = null;
  unreadable = false;
  getDirectoryError: Error | null = null;
  getDirectory = async (): Promise<FileSystemDirectoryHandle> => {
    if (this.getDirectoryError) throw this.getDirectoryError;
    return this.root as unknown as FileSystemDirectoryHandle;
  };
  entry(path: string): FakeDir | FakeFile | undefined {
    let cur: FakeDir | FakeFile = this.root;
    for (const seg of path.split('/').filter(Boolean)) {
      if (cur.kind !== 'directory') return undefined;
      const next = cur.children.get(seg);
      if (!next) return undefined;
      cur = next;
    }
    return cur;
  }
  /** Put raw bytes at `iron/scopes/<scope>/log/pending.json`, as a crash or another writer might. */
  plant(scope: string, bytes: Uint8Array | string): FakeFile {
    let dir = this.root;
    for (const seg of ['iron', 'scopes', scope, 'log']) {
      let next = dir.children.get(seg);
      if (!next) dir.children.set(seg, next = new FakeDir(seg, this));
      dir = next as FakeDir;
    }
    const file = new FakeFile('pending.json', this);
    file.bytes = typeof bytes === 'string' ? new TextEncoder().encode(bytes) : bytes;
    dir.children.set('pending.json', file);
    return file;
  }
  outboxFile(scope: string): FakeFile | undefined {
    const e = this.entry(`iron/scopes/${scope}/log/pending.json`);
    return e?.kind === 'file' ? e : undefined;
  }
}

// ---- fixtures ----

const REPLICA = '0123456789abcdef0123456789abcdef';
/** Seqs past 2^53: a JSON.parse/stringify round trip would round them. */
const U64_OUTBOX = '[{"seq":18446744073709551615,"tx":{"ops":[{"op":"set","n":9007199254740993}]}} ,\n {"seq":9007199254740993,"tx":{}}]';

function record(scope: string, over: Partial<RoomOutbox> = {}): RoomOutbox {
  return { scope, schema: 3, replica: REPLICA, after: 41, outbox: U64_OUTBOX, ...over };
}

type Backend = { name: string; make: () => { storage: ScopeStorage; fs?: FakeOpfs } };
const BACKENDS: Backend[] = [
  { name: 'memory', make: () => ({ storage: new MemoryScopeStorage() }) },
  { name: 'opfs', make: () => { const fs = new FakeOpfs(); return { storage: new OpfsScopeStorage(fs.getDirectory), fs }; } },
];

/** Records `writeRoom` must refuse before touching storage. */
function invalidRecords(scope: string): [string, unknown][] {
  const base = record(scope);
  const { outbox: _o, ...missing } = base;
  class Boxed { constructor() { Object.assign(this, base); } }
  return [
    ['lowercase scope', { ...base, scope: scope.toLowerCase() }],
    ['short scope', { ...base, scope: scope.slice(1) }],
    ['scope overflowing 128 bits', { ...base, scope: '8' + scope.slice(1) }],
    ['path traversal scope', { ...base, scope: '../' + scope.slice(3) }],
    ['non-string scope', { ...base, scope: 7 }],
    ['negative schema', { ...base, schema: -1 }],
    ['fractional schema', { ...base, schema: 1.5 }],
    ['negative zero schema', { ...base, schema: -0 }],
    ['string schema', { ...base, schema: '3' }],
    ['unsafe after', { ...base, after: 2 ** 53 }],
    ['bigint after', { ...base, after: 41n }],
    ['NaN after', { ...base, after: NaN }],
    ['uppercase replica', { ...base, replica: REPLICA.toUpperCase() }],
    ['short replica', { ...base, replica: REPLICA.slice(2) }],
    ['outbox not a string', { ...base, outbox: [] }],
    ['outbox not JSON', { ...base, outbox: '[{"seq":1' }],
    ['outbox an object', { ...base, outbox: '{}' }],
    ['outbox a JSON string', { ...base, outbox: '"[]"' }],
    ['outbox empty', { ...base, outbox: '' }],
    ['extra field', { ...base, extra: 1 }],
    ['missing field', missing],
    ['class instance', new Boxed()],
    ['array', [base]],
    ['null', null],
  ];
}

for (const { name, make } of BACKENDS) {
  describe(`room outbox (${name})`, () => {
    test('quarantining a broken log and compacting preserve pending writes', async () => {
      const { storage } = make();
      const id = newScopeId();
      await storage.create({ id, name: 'shared', created: 0, modified: 0 }, '{}', 0);
      await storage.writeRoom(record(id));
      await storage.append(id, 1, 'broken\n');
      await storage.setAside(id);
      expect((await storage.read(id))?.log).toEqual([]);
      expect(await storage.readRoom(id)).toEqual(record(id));
      await storage.replaceSnapshot(id, '{}', 0);
      expect(await storage.readRoom(id)).toEqual(record(id));
    });

    test('a room never written reads as null', async () => {
      const { storage, fs } = make();
      expect(await storage.readRoom(newScopeId())).toBeNull();
      if (fs) expect(fs.entry('iron')).toBeUndefined(); // reading creates nothing
    });

    test('round-trips with the outbox kept byte for byte', async () => {
      const { storage } = make();
      const scope = newScopeId();
      const rec = record(scope, { after: Number.MAX_SAFE_INTEGER, schema: 0 });
      await storage.writeRoom(rec);
      const back = await storage.readRoom(scope);
      expect(back).toEqual(rec);
      expect(back!.outbox).toBe(U64_OUTBOX);
      expect(back!.outbox).toContain('18446744073709551615');
      expect(back!.outbox).toContain('9007199254740993');
    });

    test('an empty outbox and after 0 (a new replica) round-trip', async () => {
      const { storage } = make();
      const scope = newScopeId();
      await storage.writeRoom(record(scope, { after: 0, outbox: '[]' }));
      expect(await storage.readRoom(scope)).toEqual(record(scope, { after: 0, outbox: '[]' }));
    });

    test('a write replaces the earlier record, and reads return copies', async () => {
      const { storage } = make();
      const scope = newScopeId();
      await storage.writeRoom(record(scope));
      await storage.writeRoom(record(scope, { after: 42, outbox: '[]' }));
      const back = (await storage.readRoom(scope))!;
      expect(back).toEqual(record(scope, { after: 42, outbox: '[]' }));
      back.after = 99;
      expect((await storage.readRoom(scope))!.after).toBe(42);
    });

    test('a caller mutating its record after writing does not change what is stored', async () => {
      const { storage } = make();
      const scope = newScopeId();
      const rec = record(scope);
      await storage.writeRoom(rec);
      rec.after = 7;
      rec.outbox = '[]';
      expect(await storage.readRoom(scope)).toEqual(record(scope));
    });

    test('invalid records are refused and leave the stored record alone', async () => {
      const { storage, fs } = make();
      const scope = newScopeId();
      const fresh = newScopeId();
      await storage.writeRoom(record(scope));
      for (const [label, bad] of invalidRecords(scope)) {
        await expect(storage.writeRoom(bad as RoomOutbox), label).rejects.toThrow();
      }
      for (const [label, bad] of invalidRecords(fresh)) {
        await expect(storage.writeRoom(bad as RoomOutbox), label).rejects.toThrow();
      }
      expect(await storage.readRoom(scope)).toEqual(record(scope));
      expect(await storage.readRoom(fresh)).toBeNull();
      if (fs) expect([...(fs.entry('iron/scopes') as FakeDir).children.keys()]).toEqual([scope]);
    });

    test('an invalid scope to read throws before any lookup', async () => {
      const { storage, fs } = make();
      for (const bad of ['', '..', '../x', 'scopes', newScopeId().toLowerCase(), '8' + newScopeId().slice(1), newScopeId() + 'A']) {
        await expect(storage.readRoom(bad), bad).rejects.toThrow(RangeError);
      }
      await expect(storage.readRoom(undefined as unknown as string)).rejects.toThrow(RangeError);
      if (fs) expect(fs.lookups).toEqual([]);
    });

    test('the pending log belongs to its scope and survives compaction', async () => {
      const { storage } = make();
      const a = newScopeId(), b = newScopeId();
      await storage.writeRoom(record(a, { after: 1, outbox: '[]' }));
      await storage.writeRoom(record(b, { after: 2 }));
      expect((await storage.readRoom(a))!.after).toBe(1);
      expect((await storage.readRoom(b))!.after).toBe(2);

      const sizeBefore = await storage.size(a);
      expect(await storage.list()).toEqual([]);
      // OPFS create asks navigator.storage to persist; Bun has no navigator.storage.
      const prevNav = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
      Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { storage: { persist: async () => true } } });
      try { await storage.create({ id: a, name: 'Local', created: 1, modified: 1 }, '{}', 0); }
      finally {
        if (prevNav) Object.defineProperty(globalThis, 'navigator', prevNav);
        else delete (globalThis as { navigator?: unknown }).navigator;
      }
      expect((await storage.list()).map(m => m.id)).toEqual([a]);
      expect(await storage.size(a)).toBeGreaterThan(sizeBefore);
      await storage.append(a, 8, '{}\n');
      await storage.replaceSnapshot(a, '{}', 1);
      expect((await storage.read(a))?.log).toEqual([]);
      expect((await storage.readRoom(a))?.after).toBe(1);
      await storage.remove(a);
      expect(await storage.list()).toEqual([]);
      expect(await storage.readRoom(a)).toBeNull();
      expect((await storage.readRoom(b))!.after).toBe(2);
    });
  });
}

describe('room outbox (memory) lifecycle', () => {
  test('each storage holds its own rooms', async () => {
    const one = new MemoryScopeStorage(), two = new MemoryScopeStorage();
    const scope = newScopeId();
    await one.writeRoom(record(scope));
    expect(await two.readRoom(scope)).toBeNull();
  });

  test('a corrupt stored record throws rather than reading as missing', async () => {
    const storage = new MemoryScopeStorage();
    const scope = newScopeId();
    (storage as unknown as { rooms: Map<string, string> }).rooms.set(scope, '{"scope":');
    await expect(storage.readRoom(scope)).rejects.toThrow();
  });
});

describe('room outbox (opfs) durability', () => {
  test('stored at iron/scopes/<scope>/log/pending.json and read back by a fresh storage', async () => {
    const fs = new FakeOpfs();
    const scope = newScopeId();
    await new OpfsScopeStorage(fs.getDirectory).writeRoom(record(scope));
    const text = new TextDecoder().decode(fs.outboxFile(scope)!.bytes);
    expect(JSON.parse(text)).toEqual(record(scope));
    expect(text).toContain('18446744073709551615'); // escaped inside a string, never a number
    expect(fs.entry('iron/rooms')).toBeUndefined();
    expect(await new OpfsScopeStorage(fs.getDirectory).readRoom(scope)).toEqual(record(scope));
  });

  test('a missing iron directory or rooms directory reads as null', async () => {
    const fs = new FakeOpfs();
    const storage = new OpfsScopeStorage(fs.getDirectory);
    expect(await storage.readRoom(newScopeId())).toBeNull();
    await storage.writeRoom(record(newScopeId()));
    expect(await storage.readRoom(newScopeId())).toBeNull(); // rooms/ exists, this scope does not
  });

  test('an unavailable OPFS fails reads and writes', async () => {
    const fs = new FakeOpfs();
    fs.getDirectoryError = domErr('SecurityError', 'denied');
    const storage = new OpfsScopeStorage(fs.getDirectory);
    await expect(storage.readRoom(newScopeId())).rejects.toThrow('denied');
    await expect(storage.writeRoom(record(newScopeId()))).rejects.toThrow('denied');
  });
});

describe('room outbox (opfs) corruption fails closed', () => {
  const corrupt: [string, (scope: string) => Uint8Array | string][] = [
    ['an empty file', () => ''],
    ['truncated JSON', s => JSON.stringify(record(s)).slice(0, -5)],
    ['invalid UTF-8', () => new Uint8Array([0x7b, 0xff, 0xfe, 0x7d])],
    ['JSON null', () => 'null'],
    ['a JSON array', s => JSON.stringify([record(s)])],
    ['another room\'s record', () => JSON.stringify(record(newScopeId()))],
    ['a missing field', s => { const { replica: _r, ...rest } = record(s); return JSON.stringify(rest); }],
    ['an extra field', s => JSON.stringify({ ...record(s), extra: true })],
    ['an outbox that is not an array', s => JSON.stringify(record(s, { outbox: '{"seq":1}' }))],
    ['an outbox that is not JSON', s => JSON.stringify(record(s, { outbox: '[1,' }))],
    ['an outbox stored as an array, not a string', s => JSON.stringify({ ...record(s), outbox: [] })],
    ['an after past 2^53', s => JSON.stringify(record(s)).replace('"after":41', '"after":18446744073709551615')],
    ['a negative after', s => JSON.stringify(record(s, { after: -1 }))],
    ['a bad replica', s => JSON.stringify(record(s, { replica: 'nope' }))],
  ];
  for (const [label, bytes] of corrupt) {
    test(label, async () => {
      const fs = new FakeOpfs();
      const scope = newScopeId();
      fs.plant(scope, bytes(scope));
      await expect(new OpfsScopeStorage(fs.getDirectory).readRoom(scope)).rejects.toThrow();
    });
  }

  test('an unreadable file', async () => {
    const fs = new FakeOpfs();
    const scope = newScopeId();
    fs.plant(scope, JSON.stringify(record(scope)));
    fs.unreadable = true;
    await expect(new OpfsScopeStorage(fs.getDirectory).readRoom(scope)).rejects.toThrow('unreadable');
  });

  test('a file where the room directory should be', async () => {
    const fs = new FakeOpfs();
    const scope = newScopeId();
    const storage = new OpfsScopeStorage(fs.getDirectory);
    await storage.writeRoom(record(newScopeId())); // creates iron/scopes
    (fs.entry('iron/scopes') as FakeDir).children.set(scope, new FakeFile(scope, fs));
    await expect(storage.readRoom(scope)).rejects.toThrow();
    await expect(storage.writeRoom(record(scope))).rejects.toThrow();
  });

  test('a directory where outbox.json should be', async () => {
    const fs = new FakeOpfs();
    const scope = newScopeId();
    fs.plant(scope, '');
    (fs.entry(`iron/scopes/${scope}/log`) as FakeDir).children.set('pending.json', new FakeDir('pending.json', fs));
    const storage = new OpfsScopeStorage(fs.getDirectory);
    await expect(storage.readRoom(scope)).rejects.toThrow();
    await expect(storage.writeRoom(record(scope))).rejects.toThrow();
  });

  test('a corrupt file is replaced by the next good write', async () => {
    const fs = new FakeOpfs();
    const scope = newScopeId();
    fs.plant(scope, 'garbage');
    const storage = new OpfsScopeStorage(fs.getDirectory);
    await expect(storage.readRoom(scope)).rejects.toThrow();
    await storage.writeRoom(record(scope));
    expect(await storage.readRoom(scope)).toEqual(record(scope));
  });
});

describe('room outbox (opfs) failed writes', () => {
  for (const stage of ['createWritable', 'write', 'close'] as const) {
    test(`a failed ${stage} keeps the earlier record`, async () => {
      const fs = new FakeOpfs();
      const scope = newScopeId();
      const storage = new OpfsScopeStorage(fs.getDirectory);
      await storage.writeRoom(record(scope));
      fs.fail = stage;
      await expect(storage.writeRoom(record(scope, { after: 42, outbox: '[]' }))).rejects.toThrow();
      expect(await storage.readRoom(scope)).toEqual(record(scope));
      if (stage !== 'createWritable') expect(fs.outboxFile(scope)!.aborts).toBe(1);
    });

    test(`a failed ${stage} on a first write leaves no file behind`, async () => {
      const fs = new FakeOpfs();
      const scope = newScopeId();
      const storage = new OpfsScopeStorage(fs.getDirectory);
      fs.fail = stage;
      await expect(storage.writeRoom(record(scope))).rejects.toThrow();
      expect(fs.outboxFile(scope)).toBeUndefined();
      expect(await storage.readRoom(scope)).toBeNull();
      await storage.writeRoom(record(scope)); // and the next write succeeds
      expect(await storage.readRoom(scope)).toEqual(record(scope));
    });
  }
});
