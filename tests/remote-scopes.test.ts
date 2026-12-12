import { test, expect } from 'bun:test';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';
import { remoteScopes } from '../src-ui/runtime/remote_scopes';

test('remote copies validate identity and schema before importing', async () => {
  const id = newScopeId();
  const snapshot = (scope = id, schema = 25) => JSON.stringify({ schema, scope, version: 20 });
  const imports: string[] = [];
  const remote = remoteScopes({
    exportText: async () => ({ name: 'local', text: snapshot() }),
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
    await expect(remote.openCopy('../bad')).rejects.toThrow('Invalid scope');
    expect(imports).toEqual([]);
    reply = snapshot();
    await remote.openCopy(id);
    expect(imports).toEqual([reply]);
  } finally {
    globalThis.fetch = original;
  }
});
