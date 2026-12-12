import type { ScopeStorage } from './scope_storage';

export type AssetStorage = Pick<ScopeStorage, 'putAsset' | 'getAsset'>;
export type AssetRequest = (path: string, init?: RequestInit) => Promise<Response>;

export const MAX_ASSET_BYTES = 32 * 1024 * 1024;

// Canonical 26-char uppercase Crockford base32 ScopeId (128 bits -> top digit 0-7).
const SCOPE_RE = /^[0-7][0-9A-HJKMNP-TV-Z]{25}$/;
const HASH_RE = /^[0-9a-f]{64}$/;

function assertScope(scope: string): void {
  if (typeof scope !== 'string' || !SCOPE_RE.test(scope)) throw new RangeError('invalid scope id');
}
function assertHash(hash: string): void {
  if (typeof hash !== 'string' || !HASH_RE.test(hash)) throw new RangeError('invalid asset hash');
}
function copyBytes(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy;
}
function cancelBody(res: Response) {
  return res.body?.cancel?.().catch(() => {});
}
async function sha256Hex(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  let hex = '';
  for (const b of new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))) hex += b.toString(16).padStart(2, '0');
  return hex;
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
    assertScope(scope);
    if (!(bytes instanceof Uint8Array)) throw new TypeError('asset bytes must be a Uint8Array');
    if (bytes.byteLength > MAX_ASSET_BYTES) throw new RangeError('asset exceeds 32 MiB limit');
    const data = copyBytes(bytes);
    const hash = await this.storage.putAsset(scope, data);
    assertHash(hash);
    const res = await this.request(`/api/scopes/${scope}/assets/${hash}`, {
      method: 'PUT',
      headers: { 'content-type': 'application/octet-stream' },
      body: data,
    });
    await cancelBody(res);
    if (!res.ok) throw new Error(`asset upload failed: HTTP ${res.status}`);
    return hash;
  }

  async read(scope: string, hash: string): Promise<Uint8Array | null> {
    assertScope(scope);
    assertHash(hash);
    const local = await this.storage.getAsset(scope, hash);
    if (local !== null) return local;
    const key = `${scope}/${hash}`;
    let task = this.inflight.get(key);
    if (!task) {
      task = this.download(scope, hash).finally(() => {
        if (this.inflight.get(key) === task) this.inflight.delete(key);
      });
      this.inflight.set(key, task);
    }
    const bytes = await task;
    return bytes ? copyBytes(bytes) : null;
  }

  private async download(scope: string, hash: string): Promise<Uint8Array | null> {
    const res = await this.request(`/api/scopes/${scope}/assets/${hash}`, { method: 'GET' });
    if (res.status === 404) { await cancelBody(res); return null; }
    if (!res.ok) { await cancelBody(res); throw new Error(`asset download failed: HTTP ${res.status}`); }
    const bytes = await readBounded(res);
    if ((await sha256Hex(bytes)) !== hash) throw new Error('asset hash mismatch');
    await this.storage.putAsset(scope, bytes);
    return bytes;
  }
}
