import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { MAX_ASSET_BYTES, RemoteAssets, type AssetRequest } from '../src-ui/runtime/remote_assets';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';

const EMPTY_SHA256 = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';
const HELLO_BYTES = new TextEncoder().encode('hello');
const HELLO_SHA256 = '2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824';

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

test('upload stores locally before PUTting raw immutable bytes and isolates caller mutations', async () => {
  const storage = new MemoryScopeStorage();
  const scope = newScopeId(1000);
  const calls: { path: string; method?: string; headers: Headers; body: Uint8Array }[] = [];

  const request: AssetRequest = async (path, init) => {
    // Local put must already be visible before the PUT completes.
    assert.deepEqual(await storage.getAsset(scope, HELLO_SHA256), HELLO_BYTES);
    const body = init?.body instanceof Uint8Array ? new Uint8Array(init.body) : new Uint8Array(0);
    calls.push({ path, method: init?.method, headers: new Headers(init?.headers), body });
    return new Response(null, { status: 204 });
  };

  const remote = new RemoteAssets(storage, request);
  const backing = new Uint8Array([99, 99, ...HELLO_BYTES, 88, 88]);
  const slice = backing.subarray(2, 2 + HELLO_BYTES.byteLength);
  const pending = remote.upload(scope, slice);
  slice[0] = 0xff; // caller mutates immediately after upload() call

  assert.equal(await pending, HELLO_SHA256);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].path, `/api/scopes/${scope}/assets/${HELLO_SHA256}`);
  assert.equal(calls[0].method, 'PUT');
  assert.equal(calls[0].headers.get('content-type'), 'application/octet-stream');
  assert.equal(calls[0].headers.get('authorization'), null);
  assert.equal(calls[0].headers.get('cookie'), null);
  assert.deepEqual(calls[0].body, HELLO_BYTES);
  assert.deepEqual(await storage.getAsset(scope, HELLO_SHA256), HELLO_BYTES);

  // Empty 0-byte upload also succeeds.
  const emptyRemote = new RemoteAssets(storage, async (path, init) => {
    assert.equal(path, `/api/scopes/${scope}/assets/${EMPTY_SHA256}`);
    assert.equal(init?.method, 'PUT');
    assert.equal((init?.body as Uint8Array).byteLength, 0);
    return new Response(null, { status: 201 });
  });
  assert.equal(await emptyRemote.upload(scope, new Uint8Array(0)), EMPTY_SHA256);
});

test('upload propagates local failure without PUT, and rejects remote error without leaking body', async () => {
  const scope = newScopeId(2000);
  let reqCalls = 0;
  const failingStorage = {
    async putAsset() { throw new Error('local write failed'); },
    async getAsset() { return null; },
  };
  const remoteLocalFail = new RemoteAssets(failingStorage, async () => {
    reqCalls++;
    return new Response(null, { status: 200 });
  });
  await assert.rejects(() => remoteLocalFail.upload(scope, HELLO_BYTES), /local write failed/);
  assert.equal(reqCalls, 0);

  const storage = new MemoryScopeStorage();
  const remoteHttpFail = new RemoteAssets(storage, async () =>
    new Response('secret-token=xyz private-stack-trace', { status: 500, statusText: 'Bearer leaked' }),
  );
  await assert.rejects(() => remoteHttpFail.upload(scope, HELLO_BYTES), (err: unknown) => {
    assert.ok(err instanceof Error);
    assert.match(err.message, /HTTP 500/);
    assert.doesNotMatch(err.message, /secret-token|private-stack-trace|Bearer|leaked/);
    return true;
  });
  // Local put already succeeded before the failed PUT.
  assert.deepEqual(await storage.getAsset(scope, HELLO_SHA256), HELLO_BYTES);
});

test('read hits local cache without GET, fetches on miss, caches verified bytes, and returns null on 404', async () => {
  const storage = new MemoryScopeStorage();
  const scopeA = newScopeId(3000);
  const scopeB = newScopeId(4000);
  const seen: string[] = [];

  const remote = new RemoteAssets(storage, async (path, init) => {
    seen.push(`${init?.method} ${path}`);
    if (path === `/api/scopes/${scopeA}/assets/${HELLO_SHA256}`) {
      return new Response(HELLO_BYTES, { status: 200 });
    }
    if (path === `/api/scopes/${scopeA}/assets/${EMPTY_SHA256}`) {
      return new Response(new Uint8Array(0), { status: 200 });
    }
    return new Response('missing-secret-detail', { status: 404 });
  });

  // Pre-populated local hit: zero network requests.
  const preBytes = new TextEncoder().encode('cached-locally');
  const preHash = await storage.putAsset(scopeA, preBytes);
  assert.deepEqual(await remote.read(scopeA, preHash), preBytes);
  assert.deepEqual(seen, []);

  // Local miss -> GET -> cached locally -> subsequent read hits local.
  assert.deepEqual(await remote.read(scopeA, HELLO_SHA256), HELLO_BYTES);
  assert.deepEqual(seen, [`GET /api/scopes/${scopeA}/assets/${HELLO_SHA256}`]);
  assert.deepEqual(await storage.getAsset(scopeA, HELLO_SHA256), HELLO_BYTES);
  assert.deepEqual(await remote.read(scopeA, HELLO_SHA256), HELLO_BYTES);
  assert.equal(seen.length, 1);

  // Empty 0-byte asset miss -> GET -> cached.
  assert.deepEqual(await remote.read(scopeA, EMPTY_SHA256), new Uint8Array(0));
  assert.equal(seen.length, 2);
  assert.deepEqual(await remote.read(scopeA, EMPTY_SHA256), new Uint8Array(0));
  assert.equal(seen.length, 2);

  // Scope isolation + 404 returns null without caching.
  assert.equal(await remote.read(scopeB, HELLO_SHA256), null);
  assert.equal(await storage.getAsset(scopeB, HELLO_SHA256), null);
  assert.equal(await remote.read(scopeB, HELLO_SHA256), null);
  assert.equal(seen.length, 4);

  // Non-404 error rejects without leaking response body or headers.
  const errRemote = new RemoteAssets(storage, async () =>
    new Response('internal-db-password=abc', { status: 403, statusText: 'token=123' }),
  );
  await assert.rejects(() => errRemote.read(scopeB, HELLO_SHA256), (err: unknown) => {
    assert.ok(err instanceof Error);
    assert.match(err.message, /HTTP 403/);
    assert.doesNotMatch(err.message, /password|token|123/);
    return true;
  });
});

test('read verifies SHA-256 before caching and never stores corrupt responses', async () => {
  const storage = new MemoryScopeStorage();
  const scope = newScopeId(5000);
  const corruptBytes = new TextEncoder().encode('tampered-payload');
  const corruptHash = await new MemoryScopeStorage().putAsset(scope, corruptBytes);
  let putCalls = 0;

  const spyStorage = {
    getAsset: (s: string, h: string) => storage.getAsset(s, h),
    putAsset: async (s: string, b: Uint8Array) => { putCalls++; return storage.putAsset(s, b); },
  };
  const remote = new RemoteAssets(spyStorage, async () => new Response(corruptBytes, { status: 200 }));

  await assert.rejects(() => remote.read(scope, HELLO_SHA256), /hash mismatch/);
  assert.equal(putCalls, 0);
  assert.equal(await storage.getAsset(scope, HELLO_SHA256), null);
  assert.equal(await storage.getAsset(scope, corruptHash), null);
  assert.equal(await storage.size(scope), 0);
});

test('enforces 32 MiB cap on upload and download (declared, streamed, and buffered) without caching', async () => {
  const storage = new MemoryScopeStorage();
  const scope = newScopeId(6000);
  let reqCalls = 0;
  let putCalls = 0;
  const spyStorage = {
    getAsset: (s: string, h: string) => storage.getAsset(s, h),
    putAsset: async (s: string, b: Uint8Array) => { putCalls++; return storage.putAsset(s, b); },
  };

  // Upload cap: rejects before touching storage or request.
  const uploadRemote = new RemoteAssets(spyStorage, async () => {
    reqCalls++;
    return new Response(null, { status: 200 });
  });
  const tooBig = new Uint8Array(MAX_ASSET_BYTES + 1);
  await assert.rejects(() => uploadRemote.upload(scope, tooBig), RangeError);
  assert.equal(putCalls, 0);
  assert.equal(reqCalls, 0);

  // Download cap via Content-Length: rejects before pulling any body chunks.
  let pulls = 0;
  let cancelled = false;
  const declaredRemote = new RemoteAssets(spyStorage, async () => new Response(
    new ReadableStream(
      {
        pull(ctrl) { pulls++; ctrl.enqueue(new Uint8Array(1024)); },
        cancel() { cancelled = true; },
      },
      { highWaterMark: 0 },
    ),
    { status: 200, headers: { 'content-length': String(MAX_ASSET_BYTES + 1) } },
  ));
  await assert.rejects(() => declaredRemote.read(scope, HELLO_SHA256), RangeError);
  assert.equal(pulls, 0);
  assert.equal(cancelled, true);
  assert.equal(putCalls, 0);

  // Download cap via streaming body (lying Content-Length): aborts as soon as cap is crossed.
  let chunksPulled = 0;
  let streamCancelled = false;
  const chunk = new Uint8Array(8 * 1024 * 1024); // 8 MiB
  const streamRemote = new RemoteAssets(spyStorage, async () => new Response(
    new ReadableStream(
      {
        pull(ctrl) {
          chunksPulled++;
          ctrl.enqueue(chunksPulled <= 4 ? chunk : new Uint8Array(1));
        },
        cancel() { streamCancelled = true; },
      },
      { highWaterMark: 0 },
    ),
    { status: 200, headers: { 'content-length': '10' } },
  ));
  await assert.rejects(() => streamRemote.read(scope, HELLO_SHA256), RangeError);
  assert.equal(chunksPulled, 5); // 4 * 8 MiB + 1 byte -> immediately stopped
  assert.equal(streamCancelled, true);
  assert.equal(putCalls, 0);

  // Download cap via fallback arrayBuffer() response without body stream.
  const bufferedRemote = new RemoteAssets(spyStorage, async () => ({
    ok: true,
    status: 200,
    headers: new Headers(),
    body: null,
    arrayBuffer: async () => new ArrayBuffer(MAX_ASSET_BYTES + 1),
  } as unknown as Response));
  await assert.rejects(() => bufferedRemote.read(scope, HELLO_SHA256), RangeError);
  assert.equal(putCalls, 0);
});

test('deduplicates simultaneous downloads, isolates returned buffers, and clears inflight on error or 404', async () => {
  const storage = new MemoryScopeStorage();
  const scopeA = newScopeId(7000);
  const scopeB = newScopeId(8000);
  const gate = deferred<Response>();
  let getCalls = 0;
  let putCalls = 0;

  const spyStorage = {
    getAsset: (s: string, h: string) => storage.getAsset(s, h),
    putAsset: async (s: string, b: Uint8Array) => { putCalls++; return storage.putAsset(s, b); },
  };
  const remote = new RemoteAssets(spyStorage, async () => {
    getCalls++;
    return gate.promise;
  });

  const waiters = Array.from({ length: 6 }, () => remote.read(scopeA, HELLO_SHA256));
  await Promise.resolve();
  gate.resolve(new Response(HELLO_BYTES, { status: 200 }));
  const results = await Promise.all(waiters);

  assert.equal(getCalls, 1);
  assert.equal(putCalls, 1);
  for (const r of results) assert.deepEqual(r, HELLO_BYTES);
  // Mutating one caller's result must not affect sibling callers or cached bytes.
  results[0]![0] = 0x00;
  assert.deepEqual(results[1], HELLO_BYTES);
  assert.deepEqual(await storage.getAsset(scopeA, HELLO_SHA256), HELLO_BYTES);

  // Concurrent 404s deduplicate and resolve null.
  const gate404 = deferred<Response>();
  let calls404 = 0;
  const remote404 = new RemoteAssets(storage, async () => { calls404++; return gate404.promise; });
  const nullWaiters = [remote404.read(scopeB, HELLO_SHA256), remote404.read(scopeB, HELLO_SHA256)];
  await Promise.resolve();
  gate404.resolve(new Response(null, { status: 404 }));
  assert.deepEqual(await Promise.all(nullWaiters), [null, null]);
  assert.equal(calls404, 1);

  // Failed in-flight download rejects all waiters and allows clean retry.
  let attempt = 0;
  const gateFail = deferred<Response>();
  const remoteRetry = new RemoteAssets(storage, async () => {
    attempt++;
    return attempt === 1 ? gateFail.promise : new Response(HELLO_BYTES, { status: 200 });
  });
  const failWaiters = [remoteRetry.read(scopeB, HELLO_SHA256), remoteRetry.read(scopeB, HELLO_SHA256)];
  await Promise.resolve();
  gateFail.resolve(new Response(null, { status: 503 }));
  const settled = await Promise.allSettled(failWaiters);
  assert.equal(attempt, 1);
  assert.ok(settled.every(s => s.status === 'rejected'));
  assert.deepEqual(await remoteRetry.read(scopeB, HELLO_SHA256), HELLO_BYTES);
  assert.equal(attempt, 2);
});

test('validates canonical uppercase Crockford scope ids, hashes, and byte types before I/O', async () => {
  const storage = new MemoryScopeStorage();
  let storageTouches = 0;
  let requestTouches = 0;
  const spyStorage = {
    getAsset: async (s: string, h: string) => { storageTouches++; return storage.getAsset(s, h); },
    putAsset: async (s: string, b: Uint8Array) => { storageTouches++; return storage.putAsset(s, b); },
  };
  const remote = new RemoteAssets(spyStorage, async () => {
    requestTouches++;
    return new Response(null, { status: 200 });
  });

  const valid = newScopeId();
  const badScopes = [
    '',
    valid.toLowerCase(),
    `8${valid.slice(1)}`, // top digit > 7 exceeds 128 bits
    `Z${valid.slice(1)}`,
    `0I${valid.slice(2)}`, // Crockford excludes I, L, O, U
    `0L${valid.slice(2)}`,
    `0O${valid.slice(2)}`,
    `0U${valid.slice(2)}`,
    valid.slice(0, 25),
    `${valid}0`,
    'valid-scope',
    'scope.1',
    '../other',
    'a/b',
  ];
  const badHashes = [
    '',
    HELLO_SHA256.toUpperCase(),
    HELLO_SHA256.slice(0, 63),
    `${HELLO_SHA256}0`,
    'g'.repeat(64),
    '../meta.json',
  ];

  for (const bad of badScopes) {
    await assert.rejects(() => remote.upload(bad, HELLO_BYTES), RangeError);
    await assert.rejects(() => remote.read(bad, HELLO_SHA256), RangeError);
  }
  for (const bad of badHashes) {
    await assert.rejects(() => remote.read(valid, bad), RangeError);
  }
  await assert.rejects(() => remote.upload(valid, 'not-bytes' as unknown as Uint8Array), TypeError);
  assert.equal(storageTouches, 0);
  assert.equal(requestTouches, 0);

  // Boundary timestamps from newScopeId() are accepted.
  for (const id of [newScopeId(0), newScopeId(0xffffffffffff)]) {
    assert.equal(await remote.upload(id, HELLO_BYTES), HELLO_SHA256);
  }
});
