// plans/specs/scopes.md §4.1 & D12: scoped OPFS content-addressed binary assets
// (`iron/scopes/<scope>/assets/<sha256>`), path safety, byte verification,
// concurrent writes, and missing/corrupt handling.
import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { MemoryScopeStorage, newScopeId, OpfsScopeStorage } from '../src-ui/runtime/scope_storage';

const EMPTY_SHA256 = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';
const HELLO_BYTES = new TextEncoder().encode('hello');
const HELLO_SHA256 = '2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824';

function domErr(name: string, message: string): Error {
  return Object.assign(new Error(message), { name });
}

class FakeOpfsFile {
  readonly kind = 'file' as const;
  bytes: Uint8Array;
  locked = false;
  writes = 0;
  aborts = 0;
  unreadable = false;
  constructor(readonly name: string, private fs: FakeOpfs, initial = new Uint8Array(0)) {
    this.bytes = new Uint8Array(initial);
  }
  async getFile(): Promise<File> {
    if (this.unreadable) throw domErr('NotReadableError', 'unreadable');
    const snap = new Uint8Array(this.bytes);
    return {
      size: snap.byteLength,
      arrayBuffer: async () => snap.buffer.slice(snap.byteOffset, snap.byteOffset + snap.byteLength),
      text: async () => new TextDecoder().decode(snap),
    } as unknown as File;
  }
  async createWritable(): Promise<FileSystemWritableFileStream> {
    if (this.locked) throw domErr('NoModificationAllowedError', `concurrent writable on ${this.name}`);
    this.locked = true;
    this.writes++;
    let staged = new Uint8Array(0);
    const fs = this.fs;
    const self = this;
    return {
      async write(data: unknown) {
        if (fs.writeDelayMs > 0) await new Promise(r => setTimeout(r, fs.writeDelayMs));
        if (fs.failNextWrite) { fs.failNextWrite = false; throw domErr('QuotaExceededError', 'disk full'); }
        staged = typeof data === 'string'
          ? new TextEncoder().encode(data)
          : new Uint8Array(data as Uint8Array);
      },
      async close() {
        if (fs.writeDelayMs > 0) await new Promise(r => setTimeout(r, fs.writeDelayMs));
        self.bytes = staged;
        self.locked = false;
      },
      async abort() {
        self.aborts++;
        self.locked = false;
      },
    } as unknown as FileSystemWritableFileStream;
  }
}

class FakeOpfsDir {
  readonly kind = 'directory' as const;
  readonly children = new Map<string, FakeOpfsDir | FakeOpfsFile>();
  constructor(readonly name: string, private fs: FakeOpfs) {}
  private checkName(name: string) {
    this.fs.lookups.push(`${this.name}/${name}`);
    if (!name || name === '.' || name === '..' || name.includes('/') || name.includes('\\')) {
      throw new TypeError(`invalid OPFS entry name: ${name}`);
    }
  }
  async getDirectoryHandle(name: string, opts?: { create?: boolean }): Promise<FileSystemDirectoryHandle> {
    this.checkName(name);
    const cur = this.children.get(name);
    if (cur) {
      if (cur.kind !== 'directory') throw domErr('TypeMismatchError', `${name} is a file`);
      return cur as unknown as FileSystemDirectoryHandle;
    }
    if (!opts?.create) throw domErr('NotFoundError', `${name} not found`);
    const next = new FakeOpfsDir(name, this.fs);
    this.children.set(name, next);
    return next as unknown as FileSystemDirectoryHandle;
  }
  async getFileHandle(name: string, opts?: { create?: boolean }): Promise<FileSystemFileHandle> {
    this.checkName(name);
    const cur = this.children.get(name);
    if (cur) {
      if (cur.kind !== 'file') throw domErr('TypeMismatchError', `${name} is a directory`);
      return cur as unknown as FileSystemFileHandle;
    }
    if (!opts?.create) throw domErr('NotFoundError', `${name} not found`);
    const next = new FakeOpfsFile(name, this.fs);
    this.children.set(name, next);
    return next as unknown as FileSystemFileHandle;
  }
  async removeEntry(name: string, opts?: { recursive?: boolean }): Promise<void> {
    const cur = this.children.get(name);
    if (!cur) throw domErr('NotFoundError', `${name} not found`);
    if (cur.kind === 'directory' && cur.children.size > 0 && !opts?.recursive) {
      throw domErr('InvalidModificationError', `${name} not empty`);
    }
    this.children.delete(name);
  }
  async *entries(): AsyncIterableIterator<[string, FileSystemHandle]> {
    for (const [k, v] of this.children) yield [k, v as unknown as FileSystemHandle];
  }
}

class FakeOpfs {
  readonly root = new FakeOpfsDir('', this);
  readonly lookups: string[] = [];
  writeDelayMs = 0;
  failNextWrite = false;
  getDirectory = async (): Promise<FileSystemDirectoryHandle> => this.root as unknown as FileSystemDirectoryHandle;
  entry(path: string): FakeOpfsDir | FakeOpfsFile | undefined {
    let cur: FakeOpfsDir | FakeOpfsFile = this.root;
    for (const seg of path.split('/').filter(Boolean)) {
      if (cur.kind !== 'directory') return undefined;
      const next = cur.children.get(seg);
      if (!next) return undefined;
      cur = next;
    }
    return cur;
  }
  file(path: string): FakeOpfsFile | undefined {
    const e = this.entry(path);
    return e?.kind === 'file' ? e : undefined;
  }
}

/** Wrapper that returns a distinct JS handle object per getDirectory() call, like real OPFS. */
function wrapDir(dir: FakeOpfsDir): FileSystemDirectoryHandle {
  return {
    kind: 'directory',
    name: dir.name,
    getDirectoryHandle: async (n: string, o?: { create?: boolean }) => wrapDir(await dir.getDirectoryHandle(n, o) as unknown as FakeOpfsDir),
    getFileHandle: (n: string, o?: { create?: boolean }) => dir.getFileHandle(n, o),
    removeEntry: (n: string, o?: { recursive?: boolean }) => dir.removeEntry(n, o),
    entries: () => dir.entries(),
  } as unknown as FileSystemDirectoryHandle;
}

test('OPFS putAsset/getAsset stores lowercase sha256 at iron/scopes/<scope>/assets/<hash> with scope isolation', async () => {
  const opfs = new FakeOpfs();
  const storage = new OpfsScopeStorage(opfs.getDirectory);
  const scopeA = newScopeId(1000);
  const scopeB = newScopeId(2000);
  const bin = Uint8Array.from({ length: 256 }, (_, i) => i);

  assert.equal(await storage.putAsset(scopeA, HELLO_BYTES), HELLO_SHA256);
  assert.equal(await storage.putAsset(scopeA, new Uint8Array(0)), EMPTY_SHA256);
  const binHash = await storage.putAsset(scopeA, bin);
  assert.match(binHash, /^[0-9a-f]{64}$/);

  assert.ok(opfs.file(`iron/scopes/${scopeA}/assets/${HELLO_SHA256}`));
  assert.ok(opfs.file(`iron/scopes/${scopeA}/assets/${EMPTY_SHA256}`));
  assert.ok(opfs.file(`iron/scopes/${scopeA}/assets/${binHash}`));

  assert.deepEqual(await storage.getAsset(scopeA, HELLO_SHA256), HELLO_BYTES);
  assert.deepEqual(await storage.getAsset(scopeA, EMPTY_SHA256), new Uint8Array(0));
  assert.deepEqual(await storage.getAsset(scopeA, binHash), bin);
  assert.equal(await storage.getAsset(scopeB, HELLO_SHA256), null);
  assert.equal(await storage.size(scopeA), HELLO_BYTES.byteLength + bin.byteLength);

  await storage.putAsset(scopeB, HELLO_BYTES);
  await storage.remove(scopeA);
  assert.equal(await storage.getAsset(scopeA, HELLO_SHA256), null);
  assert.deepEqual(await storage.getAsset(scopeB, HELLO_SHA256), HELLO_BYTES);
});

test('byte verification protects subarrays, caller mutations, and invalid types', async () => {
  const opfs = new FakeOpfs();
  opfs.writeDelayMs = 5;
  const storage = new OpfsScopeStorage(opfs.getDirectory);
  const scope = newScopeId(3000);

  // Non-zero byteOffset subarray must hash/store only the slice.
  const backing = new Uint8Array([99, 99, ...HELLO_BYTES, 88, 88]);
  const slice = backing.subarray(2, 2 + HELLO_BYTES.byteLength);
  const pending = storage.putAsset(scope, slice);
  // Mutate input immediately after calling putAsset (before write finishes).
  slice[0] = 0xff;
  assert.equal(await pending, HELLO_SHA256);

  const got = await storage.getAsset(scope, HELLO_SHA256);
  assert.deepEqual(got, HELLO_BYTES);
  // Mutating returned buffer does not affect stored bytes.
  got![0] = 0x00;
  assert.deepEqual(await storage.getAsset(scope, HELLO_SHA256), HELLO_BYTES);

  await assert.rejects(() => storage.putAsset(scope, 'not-bytes' as unknown as Uint8Array), TypeError);
});

test('path safety rejects non-canonical scope ids and malformed hashes before touching OPFS', async () => {
  const opfs = new FakeOpfs();
  const storage = new OpfsScopeStorage(opfs.getDirectory);
  const valid = newScopeId(4000);
  const badScopes = [
    '', '.', '..', '../other', '..\\other', 'a/b', 'a\\b', 'a..b', '.hidden', 'end.', 'bad\0id', 'with space', 'a'.repeat(129),
    'valid-scope', 'scope.1', valid.toLowerCase(), `8${valid.slice(1)}`, `0I${valid.slice(2)}`, `0L${valid.slice(2)}`, `0O${valid.slice(2)}`, `0U${valid.slice(2)}`, valid.slice(0, 25), `${valid}0`,
  ];
  const badHashes = ['', '.', '..', '../meta.json', 'a/b', HELLO_SHA256.toUpperCase(), HELLO_SHA256.slice(0, 63), `${HELLO_SHA256}a`, 'z'.repeat(64)];

  for (const bad of badScopes) {
    await assert.rejects(() => storage.putAsset(bad, HELLO_BYTES), RangeError);
    await assert.rejects(() => storage.getAsset(bad, HELLO_SHA256), RangeError);
  }
  for (const bad of badHashes) {
    await assert.rejects(() => storage.getAsset(valid, bad), RangeError);
  }
  assert.deepEqual(opfs.lookups, [], 'rejected inputs must never touch OPFS handles');
});

test('missing and corrupt files return null, never create dirs on read, and repair on putAsset', async () => {
  const opfs = new FakeOpfs();
  const storage = new OpfsScopeStorage(opfs.getDirectory);
  const scope = newScopeId(5000);

  // Missing root/scope/assets/file returns null without creating any directories.
  assert.equal(await storage.getAsset(scope, HELLO_SHA256), null);
  assert.equal(opfs.root.children.size, 0);

  await storage.putAsset(scope, HELLO_BYTES);
  const file = opfs.file(`iron/scopes/${scope}/assets/${HELLO_SHA256}`)!;

  // Tampered bytes -> null.
  file.bytes = new TextEncoder().encode('hellO');
  assert.equal(await storage.getAsset(scope, HELLO_SHA256), null);

  // Truncated to 0 bytes -> null.
  file.bytes = new Uint8Array(0);
  assert.equal(await storage.getAsset(scope, HELLO_SHA256), null);

  // putAsset detects corrupt existing file and overwrites it cleanly.
  assert.equal(await storage.putAsset(scope, HELLO_BYTES), HELLO_SHA256);
  assert.deepEqual(await storage.getAsset(scope, HELLO_SHA256), HELLO_BYTES);

  // Unreadable file -> null.
  file.unreadable = true;
  assert.equal(await storage.getAsset(scope, HELLO_SHA256), null);
  file.unreadable = false;

  // Directory sitting at hash path -> null.
  const assetsDir = opfs.entry(`iron/scopes/${scope}/assets`) as FakeOpfsDir;
  assetsDir.children.set(EMPTY_SHA256, new FakeOpfsDir(EMPTY_SHA256, opfs));
  assert.equal(await storage.getAsset(scope, EMPTY_SHA256), null);

  // Failed write aborts writable, removes newly created empty stub, and allows retry.
  const nextBytes = new TextEncoder().encode('retry-me');
  const nextExpected = await new MemoryScopeStorage().putAsset(scope, nextBytes);
  opfs.failNextWrite = true;
  await assert.rejects(() => storage.putAsset(scope, nextBytes), /disk full/);
  assert.equal(opfs.file(`iron/scopes/${scope}/assets/${nextExpected}`), undefined);
  assert.equal(await storage.getAsset(scope, nextExpected), null);
  const nextHash = await storage.putAsset(scope, nextBytes);
  assert.equal(nextHash, nextExpected);
  assert.deepEqual(await storage.getAsset(scope, nextHash), nextBytes);
});

test('concurrent writes coalesce cleanly, deduplicate valid files, and coordinate reads and Web Locks', async () => {
  const opfs = new FakeOpfs();
  opfs.writeDelayMs = 8;
  const storage = new OpfsScopeStorage(opfs.getDirectory);
  const scope = newScopeId(6000);

  // 8 concurrent writes of the same bytes -> single createWritable(), zero lock conflict.
  const hashes = await Promise.all(Array.from({ length: 8 }, () => storage.putAsset(scope, HELLO_BYTES)));
  assert.ok(hashes.every(h => h === HELLO_SHA256));
  const file = opfs.file(`iron/scopes/${scope}/assets/${HELLO_SHA256}`)!;
  assert.equal(file.writes, 1);

  // Subsequent idempotent putAsset verifies existing bytes and skips redundant write.
  assert.equal(await storage.putAsset(scope, HELLO_BYTES), HELLO_SHA256);
  assert.equal(file.writes, 1);

  // Concurrent writes of distinct payloads in the same scope all succeed.
  const payloads = [1, 2, 3, 4].map(n => new TextEncoder().encode(`asset-${n}`));
  const distinct = await Promise.all(payloads.map(p => storage.putAsset(scope, p)));
  for (let i = 0; i < payloads.length; i++) {
    assert.deepEqual(await storage.getAsset(scope, distinct[i]), payloads[i]);
  }

  // Concurrent getAsset during an in-flight putAsset waits and returns verified bytes.
  const fresh = new TextEncoder().encode('in-flight');
  const expectedHash = await new MemoryScopeStorage().putAsset(scope, fresh);
  const putP = storage.putAsset(scope, fresh);
  await new Promise(r => setTimeout(r, 2)); // let putAsset enter writeAsset
  const [h, readBack] = await Promise.all([putP, storage.getAsset(scope, expectedHash)]);
  assert.equal(h, expectedHash);
  assert.deepEqual(readBack, fresh);

  // Cross-instance concurrent writes with distinct root handles serialize via navigator.locks.
  const lockQueues = new Map<string, Promise<unknown>>();
  const prevNav = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'navigator', {
    configurable: true,
    value: {
      storage: { getDirectory: async () => wrapDir(opfs.root) },
      locks: {
        request: <T>(name: string, cb: () => Promise<T>) => {
          const prev = lockQueues.get(name) ?? Promise.resolve();
          const next = prev.then(cb, cb);
          lockQueues.set(name, next.catch(() => {}));
          return next;
        },
      },
    },
  });
  try {
    const sharedBytes = new TextEncoder().encode('cross-tab-asset');
    const a = new OpfsScopeStorage(async () => wrapDir(opfs.root));
    const b = new OpfsScopeStorage(async () => wrapDir(opfs.root));
    const [ha, hb] = await Promise.all([a.putAsset(scope, sharedBytes), b.putAsset(scope, sharedBytes)]);
    assert.equal(ha, hb);
    assert.equal(opfs.file(`iron/scopes/${scope}/assets/${ha}`)!.writes, 1);
    assert.deepEqual(await a.getAsset(scope, ha), sharedBytes);
    assert.deepEqual(await b.getAsset(scope, ha), sharedBytes);
  } finally {
    if (prevNav) Object.defineProperty(globalThis, 'navigator', prevNav);
    else delete (globalThis as { navigator?: unknown }).navigator;
  }
});

test('MemoryScopeStorage matches putAsset/getAsset contract, size, isolation, and remove', async () => {
  const mem = new MemoryScopeStorage();
  const scopeA = newScopeId(7000);
  const scopeB = newScopeId(8000);
  const input = new Uint8Array(HELLO_BYTES);
  const hash = await mem.putAsset(scopeA, input);
  input[0] = 0;
  assert.equal(hash, HELLO_SHA256);
  assert.equal(await mem.size(scopeA), HELLO_BYTES.byteLength);
  const got = await mem.getAsset(scopeA, hash);
  assert.deepEqual(got, HELLO_BYTES);
  got![0] = 0;
  assert.deepEqual(await mem.getAsset(scopeA, hash), HELLO_BYTES);
  assert.equal(await mem.getAsset(scopeB, hash), null);
  await assert.rejects(() => mem.putAsset('../bad', HELLO_BYTES), RangeError);
  await assert.rejects(() => mem.putAsset('S', HELLO_BYTES), RangeError);
  await assert.rejects(() => mem.putAsset(scopeA.toLowerCase(), HELLO_BYTES), RangeError);
  await assert.rejects(() => mem.getAsset(scopeA, HELLO_SHA256.toUpperCase()), RangeError);
  await mem.remove(scopeA);
  assert.equal(await mem.getAsset(scopeA, hash), null);
  assert.equal(await mem.size(scopeA), 0);
});
