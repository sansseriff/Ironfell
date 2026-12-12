import { RemoteAssets } from './remote_assets';
import { snapshotVersion, type ScopeStorage } from './scope_storage';
import type { Scopes } from './scopes';

export function scopePath(id: string) {
  if (!/^[0-7][0-9A-HJKMNP-TV-Z]{25}$/.test(id)) throw new Error('Invalid scope id');
  return `/api/scopes/${id}`;
}

export function remoteScopes(scopes: Pick<Scopes, 'exportText' | 'importText'>, storage: ScopeStorage, token?: string) {
  const request = (path: string, init: RequestInit = {}) => {
    const headers = new Headers(init.headers);
    if (token) headers.set('Authorization', `Bearer ${token}`);
    return fetch(path, { ...init, headers, redirect: 'error', mode: 'same-origin', cache: 'no-store' });
  };
  return {
    assets: new RemoteAssets(storage, request),
    async publish() {
      const { text } = await scopes.exportText();
      const id = /^\{"schema":\s*\d+,\s*"scope":\s*"([^"]+)"/.exec(text)?.[1];
      if (!id) throw new Error('No named scope is open');
      const version = snapshotVersion(text);
      const response = await request(scopePath(id), {
        method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: text,
      });
      if (response.status === 409) throw new Error('Scope already exists; duplicate locally to publish a new copy');
      if (response.status !== 201) throw new Error(`Scope upload failed (${response.status})`);
      const receipt = await response.json();
      if (receipt.id !== id || receipt.version !== version) throw new Error('Unexpected upload receipt');
      return { id, version };
    },
    async openCopy(id: string, name = `Copy of ${id}`) {
      const response = await request(`${scopePath(id)}/snapshot`);
      if (!response.ok) throw new Error(`Scope download failed (${response.status})`);
      const text = await response.text();
      const snapshot = JSON.parse(text);
      if (snapshot?.scope !== id || snapshot.version !== snapshotVersion(text)) throw new Error('Unexpected snapshot identity');
      const current = await scopes.exportText();
      const schema = /^\{"schema":\s*(\d+)/.exec(current.text)?.[1];
      if (snapshot.schema !== Number(schema)) throw new Error('Document schema mismatch');
      await scopes.importText(text, name);
    },
  };
}
