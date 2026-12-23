import { test, expect } from 'bun:test';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';
import { account, remoteScopes, scopePath } from '../src-ui/runtime/remote_scopes';

test('the packaged webview has no same-origin account server', async () => {
  const host = globalThis as typeof globalThis & { __TAURI__?: { core: object } };
  const original = globalThis.fetch;
  let requests = 0;
  try {
    globalThis.fetch = (async () => { requests++; return new Response(null, { status: 401 }); }) as typeof fetch;
    host.__TAURI__ = { core: {} };
    expect(await account()).toBeUndefined();
    expect(requests).toBe(0);
    delete host.__TAURI__;
    expect(await account()).toBeNull();
    expect(requests).toBe(1);
  } finally {
    delete host.__TAURI__;
    globalThis.fetch = original;
  }
});

test('remote copies validate identity and schema via info() without exporting and preserve exact u64 text', async () => {
  const id = newScopeId();
  const snapshot = (scope = id, schema = 25, version = '20') =>
    `{"version": ${version}, "scope": "${scope}", "schema": ${schema}, "next_ids": {"0": 18446744073709551615, "1": 9007199254740993}}`;
  const imports: string[] = [];
  let exportCalls = 0;
  const remote = remoteScopes({
    imageHashes: async () => [],
    info: async () => ({ schema: 25, scope: id, version: 20, frozen: false, busy: false }),
    exportText: async () => { exportCalls++; return { name: 'local', text: snapshot() }; },
    importText: async text => { imports.push(text); },
  }, new MemoryScopeStorage(), 'test');
  const original = globalThis.fetch;
  try {
    let reply = snapshot(newScopeId());
    globalThis.fetch = (async (path: string, init: RequestInit) => {
      expect(path).toBe(`/api/scopes/${id}/snapshot`);
      expect(new Headers(init.headers).get('Authorization')).toBe('Bearer test');
      expect(init.redirect).toBe('error');
      return new Response(reply);
    }) as typeof fetch;
    await expect(remote.openCopy(id)).rejects.toThrow('identity');
    reply = snapshot(id, 12);
    await expect(remote.openCopy(id)).rejects.toThrow('schema');
    reply = snapshot(id, 25, '9007199254740993');
    await expect(remote.openCopy(id)).rejects.toThrow('safe integer version');
    await expect(remote.openCopy('../bad')).rejects.toThrow(RangeError);
    expect(imports).toEqual([]);
    reply = snapshot();
    await remote.openCopy(id);
    expect(imports).toEqual([reply]);
    expect(imports[0]).toContain('18446744073709551615');
    expect(imports[0]).toContain('9007199254740993');
    expect(exportCalls).toBe(0);
  } finally {
    globalThis.fetch = original;
  }
});

test('publish reads structured metadata regardless of key order and sends exact u64 document text', async () => {
  const id = newScopeId();
  const docText = `{\n  "version": 7,\n  "next_ids": {"0": 18446744073709551615, "1": 9007199254740993},\n  "scope": "${id}",\n  "schema": 25\n}`;
  let currentText = docText;
  const sent: { path: string; method?: string; body: unknown }[] = [];
  const remote = remoteScopes({
    imageHashes: async () => [],
    info: async () => ({ schema: 25, scope: id, version: 7, frozen: false, busy: false }),
    exportText: async () => ({ name: 'local', text: currentText }),
    importText: async () => {},
  }, new MemoryScopeStorage(), 'tok');
  const original = globalThis.fetch;
  try {
    let replyStatus = 201;
    let replyBody: unknown = { id, version: 7 };
    globalThis.fetch = (async (path: string, init: RequestInit) => {
      sent.push({ path, method: init.method, body: init.body });
      return new Response(JSON.stringify(replyBody), { status: replyStatus });
    }) as typeof fetch;

    expect(await remote.publish()).toEqual({ id, version: 7 });
    expect(sent).toEqual([{ path: `/api/scopes/${id}?name=local`, method: 'PUT', body: docText }]);
    expect(sent[0].body).toContain('18446744073709551615');
    expect(sent[0].body).toContain('9007199254740993');

    // Unnamed scope is refused before network.
    currentText = JSON.stringify({ schema: 25, version: 7 });
    await expect(remote.publish()).rejects.toThrow('No named scope');
    expect(sent.length).toBe(1);

    // Non-canonical scope id is refused with RangeError before network.
    currentText = JSON.stringify({ schema: 25, scope: 'valid-scope', version: 7 });
    await expect(remote.publish()).rejects.toThrow(RangeError);
    expect(sent.length).toBe(1);

    // Unsafe u64 version is refused before network.
    currentText = `{"schema": 25, "scope": "${id}", "version": 9007199254740993}`;
    await expect(remote.publish()).rejects.toThrow('safe integer version');
    expect(sent.length).toBe(1);

    // Bad receipt is rejected.
    currentText = docText;
    replyBody = { id, version: 8 };
    await expect(remote.publish()).rejects.toThrow('receipt');

    // Conflict surfaces clear message.
    replyStatus = 409;
    await expect(remote.publish()).rejects.toThrow('already exists');
  } finally {
    globalThis.fetch = original;
  }
});

test('scopePath enforces canonical Crockford ScopeId rules matching storage and assets', () => {
  const valid = newScopeId();
  expect(scopePath(valid)).toBe(`/api/scopes/${valid}`);
  for (const bad of ['', '../bad', 'valid-scope', 'scope.1', valid.toLowerCase(), `8${valid.slice(1)}`, `0I${valid.slice(2)}`, `${valid}0`]) {
    expect(() => scopePath(bad)).toThrow(RangeError);
  }
});

test('publication preflights all images and refuses a different snapshot at the same version', async () => {
  const storage = new MemoryScopeStorage();
  const id = newScopeId();
  const text = JSON.stringify({ schema: 26, scope: id, version: 9 });
  const hashes = [await storage.putAsset(id, new Uint8Array([1])), 'a'.repeat(64)];
  const remote = remoteScopes({
    info: async () => ({ schema: 26, scope: id, version: 9, frozen: false, busy: false }),
    imageHashes: async snapshot => { expect(snapshot).toBe(text); return hashes; },
    exportText: async () => ({ name: 'local', text }),
    importText: async () => {},
  }, storage);
  const original = globalThis.fetch;
  const calls: string[] = [];
  try {
    globalThis.fetch = (async (path: string) => {
      calls.push(path);
      return path.endsWith('/snapshot') ? new Response(text + ' ') : new Response(null, { status: 409 });
    }) as typeof fetch;
    await expect(remote.publish()).rejects.toThrow('Missing image asset');
    expect(calls).toEqual([]);
    hashes.pop();
    await expect(remote.publish()).rejects.toThrow('already exists');
    expect(calls).toEqual([scopePath(id) + '/assets/' + hashes[0], scopePath(id) + '/snapshot']);
  } finally { globalThis.fetch = original; }
});

test('restages only missing dependencies and never stores a remote copy under its source id', async () => {
  const storage = new MemoryScopeStorage();
  const id = newScopeId(), source = newScopeId();
  const bytes = [new Uint8Array([1]), new Uint8Array([2])];
  const hashes = await Promise.all(bytes.map(data => storage.putAsset(id, data)));
  const text = (scope: string) => JSON.stringify({ schema: 27, scope, version: 9 });
  let imported: Map<string, Uint8Array> | undefined;
  const remote = remoteScopes({
    info: async () => ({ schema: 27, scope: id, version: 9, frozen: false, busy: false }),
    imageHashes: async () => hashes,
    exportText: async () => ({ name: 'local', text: text(id) }),
    importText: async (_, __, images) => { imported = images; },
  }, storage);
  const original = globalThis.fetch;
  const uploads: string[] = [];
  let attempts = 0;
  try {
    globalThis.fetch = (async (path: string, init: RequestInit) => {
      if (path.endsWith('/snapshot')) return new Response(text(source));
      if (path.includes('/assets/')) {
        const hash = path.split('/').pop()!;
        if (init.method === 'GET') return new Response(bytes[hashes.indexOf(hash)]);
        uploads.push(hash);
        return new Response(null, { status: 201 });
      }
      expect(init.body).toBe(text(id));
      return ++attempts === 1 ? Response.json({ missing: [hashes[1]] }, { status: 422 })
        : Response.json({ id, version: 9 }, { status: 201 });
    }) as typeof fetch;
    await remote.publish();
    expect(uploads).toEqual([...hashes, hashes[1]]);
    await remote.openCopy(source);
    expect(imported?.size).toBe(2);
    for (const hash of hashes) expect(await storage.getAsset(source, hash)).toBeNull();
  } finally { globalThis.fetch = original; }
});
