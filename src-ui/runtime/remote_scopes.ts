import { isNativeHost } from './native_host';
import { RemoteAssets } from './remote_assets';
import { copyBytes, assertScopeId, isNonNegSafeInt, readSnapshotMeta, type ScopeStorage } from './scope_storage';

export type ScopeInfo = import('./protocol.generated').ScopeInfo;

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

/** A document on the server that this account can open. */
export type SharedScope = { id: string; name: string; updated_at: string; org?: string; org_id?: string; role?: 'viewer' | 'editor' | 'owner' };

/** Who is signed in on this site: null for nobody, undefined where the site
 *  has no accounts (a static host). */
export async function account(): Promise<{ username: string; name: string } | null | undefined> {
  // The packaged webview serves local assets and has no account server.
  if (isNativeHost()) return undefined;
  const response = await fetch('/api/me', { cache: 'no-store' }).catch(() => undefined);
  if (response?.status === 401) return null;
  if (!response?.ok || !response.headers.get('Content-Type')?.includes('json')) return undefined;
  return response.json();
}

/** What the signed-in account can open, the latest first. */
export async function sharedScopes(token?: string): Promise<SharedScope[]> {
  const response = await fetch('/api/scopes', {
    headers: token ? { Authorization: `Bearer ${token}` } : {}, redirect: 'error', mode: 'same-origin', cache: 'no-store',
  });
  if (!response.ok) throw new Error(`Shared documents did not load (${response.status})`);
  const list = await response.json();
  if (!Array.isArray(list)) throw new Error('Unexpected list of shared documents');
  return list;
}

/** The format of a shared document this account may open; null when there is
 *  no such document for it. The server hands it over without reading it. */
export async function sharedSchema(id: string): Promise<number | null> {
  const response = await fetch(scopePath(id), { cache: 'no-store' });
  if ([400, 403, 404].includes(response.status)) return null;
  if (!response.ok) throw new Error(`The shared document did not load (${response.status})`);
  return (await response.json()).snapshot.schema;
}

/** Someone connected to a document now, by their connection's number. */
export type Person = { client: number; username: string; name: string };

export async function peopleIn(id: string): Promise<Person[]> {
  const response = await fetch(`${scopePath(id)}/people`, { cache: 'no-store' });
  return response.ok ? response.json() : [];
}

/** A group whose members share documents. Everyone has one of their own. */
export type Org = { id: string; name: string; role: 'viewer' | 'editor' | 'owner'; personal: boolean };

/** Where the signed-in account may put a document, its own place first. */
export async function writableOrgs(): Promise<Org[]> {
  if (!await account()) return [];
  const response = await fetch('/api/orgs', { cache: 'no-store' });
  if (!response.ok) throw new Error(`Organisations did not load (${response.status})`);
  const orgs: Org[] = await response.json();
  return orgs.filter(o => o.role !== 'viewer').sort((a, b) => Number(b.personal) - Number(a.personal));
}

/** End this browser's session. Documents kept on this computer stay. */
export async function signOut() {
  const response = await fetch('/auth/logout', { method: 'POST' });
  if (!response.ok) throw new Error(`Signing out failed (${response.status})`);
}

/** The site's sign-in page, which comes back to `next`. */
export const signInUrl = (next = location.pathname + location.search) => `/login/?next=${encodeURIComponent(next)}`;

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
    list: () => sharedScopes(token),
    async rename(id: string, name: string) {
      const response = await request(scopePath(id), {
        method: 'PATCH', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name }),
      });
      if (!response.ok) throw new Error(`The shared document was not renamed (${response.status})`);
    },
    /** Share the open document, in the account's own place unless `org` names another. */
    async publish(org?: string) {
      const { name, text } = await scopes.exportText();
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
      const publish = () => request(`${scopePath(id)}?name=${encodeURIComponent(name)}${org ? `&org=${org}` : ''}`, {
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
