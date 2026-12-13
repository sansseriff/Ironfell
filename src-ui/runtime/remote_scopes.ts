import { RemoteAssets } from './remote_assets';
import { snapshotImages, assertScopeId, isNonNegSafeInt, readSnapshotMeta, type ScopeStorage } from './scope_storage';

export interface ScopeInfo {
  schema: number;
  scope: string | null;
  version: number;
  busy?: boolean;
}

export interface RemoteScopeHost {
  info(): Promise<ScopeInfo>;
  exportText(): Promise<{ name: string; text: string }>;
  importText(text: string, name: string): Promise<void>;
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
  return {
    assets,
    async publish() {
      const { text } = await scopes.exportText();
      const { scope: id, version } = readSnapshotMeta(text);
      if (id === null) throw new Error('No named scope is open');
      const response = await request(scopePath(id), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: text,
      });
      if (response.status === 409) {
        await response.body?.cancel?.().catch(() => {});
        throw new Error('Scope already exists; duplicate locally to publish a new copy');
      }
      if (response.status !== 201) {
        await response.body?.cancel?.().catch(() => {});
        throw new Error(`Scope upload failed (${response.status})`);
      }
      const receipt = await response.json();
      if (!receipt || typeof receipt !== 'object' || receipt.id !== id || receipt.version !== version) {
        throw new Error('Unexpected upload receipt');
      }
      for (const hash of snapshotImages(text)) {
        const bytes = await storage.getAsset(id, hash);
        if (!bytes) throw new Error(`Missing image asset ${hash}`);
        await assets.upload(id, bytes);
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
      for (const hash of snapshotImages(text)) {
        if (!await assets.read(id, hash)) throw new Error(`Missing image asset ${hash}`);
      }
      await scopes.importText(text, name);
    },
  };
}
