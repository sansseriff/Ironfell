import { assertAssetHash, assertScopeId, copyBytes, sha256Hex, type ScopeStorage } from './scope_storage';

export type AssetStorage = Pick<ScopeStorage, 'putAsset' | 'getAsset'>;
export type AssetRequest = (path: string, init?: RequestInit) => Promise<Response>;

export const MAX_ASSET_BYTES = 32 * 1024 * 1024;

function cancelBody(res: Response) {
  return res.body?.cancel?.().catch(() => {});
}
async function readBounded(res: Response): Promise<Uint8Array<ArrayBuffer>> {
  const declared = Number(res.headers?.get('content-length') ?? 0);
  if (Number.isFinite(declared) && declared > MAX_ASSET_BYTES) {
    await cancelBody(res);
    throw new RangeError('asset exceeds 32 MiB limit');
  }
  if (res.body && typeof res.body.getReader === 'function') {
    const reader = res.body.getReader();
    const chunks: Uint8Array[] = [];
    let total = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        if (!value?.byteLength) continue;
        if ((total += value.byteLength) > MAX_ASSET_BYTES) {
          await reader.cancel().catch(() => {});
          throw new RangeError('asset exceeds 32 MiB limit');
        }
        chunks.push(value);
      }
    } finally { reader.releaseLock(); }
    const out = new Uint8Array(total);
    let off = 0;
    for (const c of chunks) { out.set(c, off); off += c.byteLength; }
    return out;
  }
  const bytes = new Uint8Array(await res.arrayBuffer());
  if (bytes.byteLength > MAX_ASSET_BYTES) throw new RangeError('asset exceeds 32 MiB limit');
  return bytes;
}

export class RemoteAssets {
  private readonly inflight = new Map<string, Promise<Uint8Array | null>>();

  constructor(private readonly storage: AssetStorage, private readonly request: AssetRequest) {}

  async upload(scope: string, bytes: Uint8Array): Promise<string> {
    assertScopeId(scope);
    if (!(bytes instanceof Uint8Array)) throw new TypeError('asset bytes must be a Uint8Array');
    if (bytes.byteLength > MAX_ASSET_BYTES) throw new RangeError('asset exceeds 32 MiB limit');
    const data = copyBytes(bytes);
    const hash = await this.storage.putAsset(scope, data);
    assertAssetHash(hash);
    await this.put(scope, hash, data, false);
    return hash;
  }

  /** A conflict while staging means the scope already exists. */
  async put(scope: string, hash: string, data: Uint8Array<ArrayBuffer>, stage: boolean) {
    assertScopeId(scope);
    assertAssetHash(hash);
    const res = await this.request(`/api/scopes/${scope}/assets/${hash}`, {
      method: 'PUT',
      headers: { 'content-type': 'application/octet-stream', ...(stage && { 'x-iron-stage': '1' }) },
      body: data,
    });
    await cancelBody(res);
    if (stage && res.status === 409) return false;
    if (!res.ok) throw new Error(`asset upload failed: HTTP ${res.status}`);
    return true;
  }

  async read(scope: string, hash: string): Promise<Uint8Array | null> {
    assertScopeId(scope);
    assertAssetHash(hash);
    const local = await this.storage.getAsset(scope, hash);
    if (local !== null) return local;
    const key = `${scope}/${hash}`;
    let task = this.inflight.get(key);
    if (!task) {
      task = this.download(scope, hash).then(async bytes => {
        if (bytes) await this.storage.putAsset(scope, bytes);
        return bytes;
      }).finally(() => {
        if (this.inflight.get(key) === task) this.inflight.delete(key);
      });
      this.inflight.set(key, task);
    }
    const bytes = await task;
    return bytes ? copyBytes(bytes) : null;
  }

  async download(scope: string, hash: string): Promise<Uint8Array | null> {
    assertScopeId(scope);
    assertAssetHash(hash);
    // Keep retries inside the shared in-flight read, before verifying or caching bytes.
    let res: Response;
    for (let attempt = 0; ; attempt++) {
      if (attempt) await new Promise(resolve => setTimeout(resolve, 150 * 4 ** (attempt - 1)));
      try {
        res = await this.request(`/api/scopes/${scope}/assets/${hash}`, { method: 'GET' });
      } catch (error) {
        if (attempt < 2 && error instanceof TypeError) continue;
        throw error;
      }
      if (attempt === 2 || ![500, 502, 503, 504].includes(res.status)) break;
      await cancelBody(res);
    }
    if (res.status === 404) { await cancelBody(res); return null; }
    if (!res.ok) { await cancelBody(res); throw new Error(`asset download failed: HTTP ${res.status}`); }
    const bytes = await readBounded(res);
    if ((await sha256Hex(bytes)) !== hash) throw new Error('asset hash mismatch');
    return bytes;
  }
}
