import { RemoteAssets } from './remote_assets';
import { copyBytes, assertScopeId, isNonNegSafeInt, readSnapshotMeta, type ScopeStorage } from './scope_storage';

export interface ScopeInfo {
  schema: number;
  scope: string | null;
  version: number;
  frozen: boolean;
  busy: boolean;
}

export interface RemoteScopeHost {
  imageHashes(text: string): Promise<string[]>;
  info(): Promise<ScopeInfo>;
  exportText(): Promise<{ name: string; text: string }>;
  importText(text: string, name: string, images: Map<string, Uint8Array>): Promise<void>;
}

export function scopePath(id: string): string {
  assertScopeId(id);
  return `/api/scopes/${id}`;
}

export function remoteScopes(scopes: RemoteScopeHost, storage: ScopeStorage, token?: string) {
  const request = (path: string, init: RequestInit = {}) => {
    const headers = new Headers(init.headers);
    if (token) headers.set('Authorization', `Bearer ${token}`);
    return fetch(path, { ...init, headers, redirect: 'error', mode: 'same-origin', cache: 'no-store' });
  };
  const assets = new RemoteAssets(storage, request);
  const matches = async (id: string, text: string) => {
    const existing = await request(`${scopePath(id)}/snapshot`);
    return existing.ok && await existing.text() === text;
  };
  return {
    assets, matches,
    async publish() {
      const { text } = await scopes.exportText();
      const { scope: id, version } = readSnapshotMeta(text);
      if (id === null) throw new Error('No named scope is open');
      const hashes = await scopes.imageHashes(text);
      // Stage verified bytes before the single request that makes the scope visible.
      const existing = async () => {
        if (!await matches(id, text))
          throw new Error('Scope already exists; duplicate locally to publish a new copy');
        return { id, version };
      };
      const read = async (hash: string) => {
        const bytes = await storage.getAsset(id, hash);
        if (!bytes) throw new Error(`Missing image asset ${hash}`);
        return bytes;
      };
      for (const hash of hashes) await read(hash);
      for (const hash of hashes) {
        if (!await assets.put(id, hash, copyBytes(await read(hash)), true)) return existing();
      }
      const publish = () => request(scopePath(id), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: text,
      });
      let response = await publish();
      if (response.status === 422) {
        const { missing } = await response.json();
        if (!Array.isArray(missing) || !missing.length || missing.some(hash => !hashes.includes(hash)))
          throw new Error('The server requires assets outside this revision. Check the document schema.');
        for (const hash of new Set<string>(missing)) {
          if (!await assets.put(id, hash, copyBytes(await read(hash)), true)) return existing();
        }
        response = await publish();
      }
      if (response.status === 409) {
        await response.body?.cancel?.().catch(() => {});
        return existing();
      } else if (response.status === 201) {
        const receipt = await response.json();
        if (receipt?.id !== id || receipt.version !== version) throw new Error('Unexpected upload receipt');
      } else {
        await response.body?.cancel?.().catch(() => {});
        throw new Error(`Scope upload failed (${response.status})`);
      }
      return { id, version };
    },
    async openCopy(id: string, name = `Copy of ${id}`) {
      const path = scopePath(id);
      const response = await request(`${path}/snapshot`);
      if (!response.ok) {
        await response.body?.cancel?.().catch(() => {});
        throw new Error(`Scope download failed (${response.status})`);
      }
      const text = await response.text();
      const snapshot = readSnapshotMeta(text);
      if (snapshot.scope !== id) throw new Error('Unexpected snapshot identity');
      const { schema } = await scopes.info();
      if (!isNonNegSafeInt(schema) || snapshot.schema !== schema) throw new Error('Document schema mismatch');
      const images = new Map<string, Uint8Array>();
      for (const hash of await scopes.imageHashes(text)) {
        const bytes = await storage.getAsset(id, hash) ?? await assets.download(id, hash);
        if (!bytes) throw new Error(`Missing image asset ${hash}`);
        images.set(hash, bytes);
      }
      await scopes.importText(text, name, images);
    },
  };
}
