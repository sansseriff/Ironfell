/**
 * Where scopes live (plans/specs/scopes.md §4): per scope, versioned
 * snapshots, the log as one small segment file per batch of committed
 * transactions, and metadata. The engine provides the snapshot and the
 * transactions; this only stores them. The web implementation is OPFS on
 * Chromium; the memory one serves tests, `?demo` and the native build. When a
 * server arrives, a server-backed implementation plugs in here (§8).
 *
 *   <OPFS root>/iron/
 *     index.json                      { last }: the scope to open at boot
 *     scopes/<id>/meta.json           ScopeMeta
 *     scopes/<id>/snapshot-<v>.json   the canonical document; normally one
 *     scopes/<id>/log/<first>.ndjson  one segment per batch
 *     scopes/<id>/log-broken-<time>/  segments a replay could not apply
 *     scopes/<id>/workspace.json      the dock layout (D10): which views are
 *                                     open, where; workspace state, never
 *                                     in the document or its undo
 *     scopes/<id>/chats.json          the chat panels' conversations
 *                                     (src-ui/chat/sessions.svelte.ts):
 *                                     workspace state too
 *     scopes/<id>/assets/<sha256>     content-addressed binary assets (D12)
 *     scopes/<scope>/log/pending.json       unconfirmed replica transactions and receipt cursor
 */

export interface ScopeMeta {
  id: string;
  name: string;
  /** Milliseconds since the epoch. */
  created: number;
  modified: number;
  remote?: boolean;
}

export interface StoredScope {
  meta: ScopeMeta;
  /** The newest snapshot that parses, and its version. */
  snapshot: string;
  version: number;
  /** Every logged transaction newer than the snapshot's oldest segment, one
   *  JSON line each, in version order (the engine skips ones the snapshot
   *  already holds). */
  log: string[];
  /** Bytes of log, for the compaction threshold. */
  logBytes: number;
  /** The dock layout last saved with it (`workspace.json`), if any. */
  workspace: string | null;
}

export type RoomOutbox = {
  scope: string;
  schema: number;
  replica: string;
  after: number;
  outbox: string;
};

export interface ScopeStorage {
  readonly kind: 'opfs' | 'memory';
  list(): Promise<ScopeMeta[]>;
  /** The scope boot opens, if it still exists. */
  last(): Promise<string | null>;
  setLast(id: string): Promise<void>;
  create(meta: ScopeMeta, snapshot: string, version: number): Promise<void>;
  read(id: string): Promise<StoredScope | null>;
  /** One new segment holding `ndjson`, whose first transaction is `first`. */
  append(id: string, first: number, ndjson: string): Promise<void>;
  /** Write `snapshot` at `version`, then drop older snapshots and the
   *  segments it covers. A crash at any point leaves one whole snapshot. */
  compact(id: string, snapshot: string, version: number): Promise<void>;
  /** A reconnect can rewind the local version. Drop the previous log generation. */
  replaceSnapshot(id: string, snapshot: string, version: number): Promise<void>;
  /** Move every segment to `log-broken-<time>/`, kept for inspection. */
  setAside(id: string): Promise<void>;
  writeMeta(meta: ScopeMeta): Promise<void>;
  /** Replace the scope's dock layout (`workspace.json`). */
  writeWorkspace(id: string, json: string): Promise<void>;
  /** The scope's chat conversations (`chats.json`), if any were saved. */
  readChats(id: string): Promise<string | null>;
  /** Replace the scope's chat conversations (`chats.json`). */
  writeChats(id: string, json: string): Promise<void>;
  /** Store binary bytes at `assets/<sha256>` and return lowercase sha256 hex. */
  putAsset(scope: string, bytes: Uint8Array): Promise<string>;
  /** Read verified binary bytes at `assets/<sha256>`, or null if missing/corrupt. */
  getAsset(scope: string, hash: string): Promise<Uint8Array | null>;
  assetHashes(scope: string): Promise<string[]>;
  /** Read durable room outbox at `iron/scopes/<scope>/log/pending.json`, or null if missing. */
  readRoom(scope: string): Promise<RoomOutbox | null>;
  /** Atomically persist room outbox at `iron/scopes/<scope>/log/pending.json`. Caller holds Web Lock. */
  writeRoom(record: RoomOutbox): Promise<void>;
  remove(id: string): Promise<void>;
  /** Bytes the scope's files hold (snapshots, log, set-aside segments). */
  size(id: string): Promise<number>;
  /** Storage used and available to the origin, when the browser says. */
  estimate(): Promise<{ usage: number; quota: number } | null>;
}

/** 128 random bits as 26 Crockford base32 characters, the top digit holding
 *  three (`iron_document::ScopeId`). The first 48 bits are the time, as a
 *  ULID's are, so ids created later sort later (D1). */
export function newScopeId(now = Date.now()): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  let t = BigInt(Math.floor(now));
  for (let i = 5; i >= 0; i--) { bytes[i] = Number(t & 0xffn); t >>= 8n; }
  let n = 0n;
  for (const b of bytes) n = (n << 8n) | BigInt(b);
  const alphabet = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
  let out = '';
  for (let i = 25; i >= 0; i--) out += alphabet[Number((n >> BigInt(5 * i)) & 31n)];
  return out;
}

/** Only constant mesh image slots are external PNG references. Never rewrite the snapshot. */
export function snapshotImages(text: string): string[] {
  const meshes: Record<string, { image?: unknown }> = JSON.parse(text).facets?.mesh ?? {};
  return [...new Set(Object.values(meshes).flatMap(({ image }) =>
    typeof image === 'string' && ASSET_HASH_RE.test(image) ? [image] : []))];
}

export function snapshotVersion(snapshot: string): number {
  const version = JSON.parse(snapshot)?.version;
  if (!isNonNegSafeInt(version)) throw new Error('snapshot has no safe integer version');
  return version;
}

function parses(text: string): boolean {
  try { JSON.parse(text); return true; } catch { return false; }
}

const pad = (n: number) => String(n).padStart(12, '0');
const lines = (ndjson: string) => ndjson.split('\n').filter(l => l.trim() !== '');
/** Canonical 26-char uppercase Crockford base32 ScopeId (128 bits -> top digit 0-7). */
const SCOPE_ID_RE = /^[0-7][0-9A-HJKMNP-TV-Z]{25}$/;
const ASSET_HASH_RE = /^[0-9a-f]{64}$/;
const REPLICA_RE = /^[0-9a-f]{32}$/;
const ROOM_KEYS = ['scope', 'schema', 'replica', 'after', 'outbox'] as const;

export interface SnapshotMeta {
  schema: number;
  scope: string | null;
  version: number;
}

export function isScopeId(id: unknown): id is string {
  return typeof id === 'string' && SCOPE_ID_RE.test(id);
}
export function assertScopeId(scope: string): void {
  if (!isScopeId(scope)) throw new RangeError('Invalid scope id');
}
export function assertAssetHash(hash: string): void {
  if (typeof hash !== 'string' || !ASSET_HASH_RE.test(hash)) throw new RangeError('Invalid asset hash');
}
export function isNonNegSafeInt(n: unknown): n is number {
  return typeof n === 'number' && Number.isSafeInteger(n) && n >= 0 && !Object.is(n, -0);
}

/** Read structured header metadata from a canonical document JSON string
 *  without modifying or re-serializing the opaque text. */
export function readSnapshotMeta(text: string): SnapshotMeta {
  let raw: unknown;
  try { raw = JSON.parse(text); } catch { throw new Error('Invalid snapshot JSON'); }
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) throw new Error('Invalid snapshot JSON');
  const obj = raw as Record<string, unknown>;
  if (!isNonNegSafeInt(obj.schema)) throw new Error('Snapshot has no valid schema');
  if (!isNonNegSafeInt(obj.version)) throw new Error('Snapshot has no safe integer version');
  if (obj.scope !== undefined && obj.scope !== null && typeof obj.scope !== 'string') {
    throw new Error('Snapshot has invalid scope');
  }
  return { schema: obj.schema, scope: obj.scope ?? null, version: obj.version };
}

function isNotFound(err: unknown): boolean {
  return typeof err === 'object' && err !== null && (err as { name?: unknown }).name === 'NotFoundError';
}
function validateRoomOutbox(raw: unknown, expectedScope?: string): RoomOutbox {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) throw new RangeError('invalid room outbox');
  const proto = Object.getPrototypeOf(raw);
  if (proto !== Object.prototype && proto !== null) throw new RangeError('invalid room outbox');
  const r = raw as Record<string, unknown>;
  const keys = Object.keys(r);
  const keySet = new Set(keys);
  if (keys.length !== ROOM_KEYS.length || !ROOM_KEYS.every(k => keySet.has(k))) throw new RangeError('invalid room outbox fields');
  assertScopeId(r.scope as string);
  if (expectedScope !== undefined && r.scope !== expectedScope) throw new Error('room outbox scope mismatch');
  if (!isNonNegSafeInt(r.schema)) throw new RangeError('invalid room schema');
  if (typeof r.replica !== 'string' || !REPLICA_RE.test(r.replica)) throw new RangeError('invalid room replica');
  if (!isNonNegSafeInt(r.after)) throw new RangeError('invalid room after');
  if (typeof r.outbox !== 'string') throw new RangeError('invalid room outbox payload');
  let parsed: unknown;
  try { parsed = JSON.parse(r.outbox); } catch { throw new RangeError('invalid room outbox JSON'); }
  if (!Array.isArray(parsed)) throw new RangeError('room outbox must be a JSON array');
  return { scope: r.scope as string, schema: r.schema, replica: r.replica, after: r.after, outbox: r.outbox };
}
function parseRoomOutbox(text: string, scope: string): RoomOutbox {
  let parsed: unknown;
  try { parsed = JSON.parse(text); } catch { throw new Error('corrupt room outbox JSON'); }
  return validateRoomOutbox(parsed, scope);
}
export function copyBytes(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  if (!(bytes instanceof Uint8Array)) throw new TypeError('asset bytes must be a Uint8Array');
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy;
}
export async function sha256Hex(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  let hex = '';
  for (const b of new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))) hex += b.toString(16).padStart(2, '0');
  return hex;
}
function bytesEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.byteLength !== b.byteLength) return false;
  for (let i = 0; i < a.byteLength; i++) if (a[i] !== b[i]) return false;
  return true;
}

// ---- memory ---------------------------------------------------------------

interface MemoryScope { meta: ScopeMeta; snapshots: Map<number, string>; segments: Map<number, string>; broken: Map<string, Map<number, string>>; workspace: string | null; chats?: string | null }

export class MemoryScopeStorage implements ScopeStorage {
  readonly kind = 'memory' as const;
  private scopes = new Map<string, MemoryScope>();
  private assets = new Map<string, Map<string, Uint8Array<ArrayBuffer>>>();
  private rooms = new Map<string, string>();
  private lastId: string | null = null;

  async list() { return [...this.scopes.values()].map(s => ({ ...s.meta })); }
  async last() { return this.lastId && this.scopes.has(this.lastId) ? this.lastId : null; }
  async setLast(id: string) { this.lastId = id; }
  async create(meta: ScopeMeta, snapshot: string, version: number) {
    this.scopes.set(meta.id, { meta: { ...meta }, snapshots: new Map([[version, snapshot]]), segments: new Map(), broken: new Map(), workspace: null });
  }
  async read(id: string): Promise<StoredScope | null> {
    const s = this.scopes.get(id);
    if (!s) return null;
    const snap = [...s.snapshots].sort((a, b) => b[0] - a[0]).find(([, t]) => parses(t));
    if (!snap) return null;
    const segs = [...s.segments].sort((a, b) => a[0] - b[0]).map(([, t]) => t);
    return { meta: { ...s.meta }, snapshot: snap[1], version: snap[0], log: segs.flatMap(lines), logBytes: segs.reduce((n, t) => n + t.length, 0), workspace: s.workspace };
  }
  async append(id: string, first: number, ndjson: string) {
    this.scopes.get(id)?.segments.set(first, ndjson);
  }
  replaceSnapshot(id: string, snapshot: string, version: number) {
    return this.compact(id, snapshot, version, true);
  }
  async compact(id: string, snapshot: string, version: number, replace = false) {
    const s = this.scopes.get(id);
    if (!s) return;
    s.snapshots.set(version, snapshot);
    for (const v of [...s.snapshots.keys()]) if (v !== version && (replace || v < version)) s.snapshots.delete(v);
    for (const first of [...s.segments.keys()]) if (replace || first <= version) s.segments.delete(first);
  }
  async setAside(id: string) {
    const s = this.scopes.get(id);
    if (!s || s.segments.size === 0) return;
    s.broken.set(`log-broken-${Date.now()}`, s.segments);
    s.segments = new Map();
  }
  async writeMeta(meta: ScopeMeta) {
    const s = this.scopes.get(meta.id);
    if (s) s.meta = { ...meta };
  }
  async writeWorkspace(id: string, json: string) {
    const s = this.scopes.get(id);
    if (s) s.workspace = json;
  }
  async readChats(id: string) { return this.scopes.get(id)?.chats ?? null; }
  async writeChats(id: string, json: string) {
    const s = this.scopes.get(id);
    if (s) s.chats = json;
  }
  async putAsset(scope: string, bytes: Uint8Array): Promise<string> {
    assertScopeId(scope);
    const data = copyBytes(bytes);
    const hash = await sha256Hex(data);
    let bucket = this.assets.get(scope);
    if (!bucket) this.assets.set(scope, bucket = new Map());
    bucket.set(hash, data);
    return hash;
  }
  async assetHashes(scope: string) {
    assertScopeId(scope);
    return [...(this.assets.get(scope)?.keys() ?? [])];
  }
  async getAsset(scope: string, hash: string): Promise<Uint8Array | null> {
    assertScopeId(scope);
    assertAssetHash(hash);
    const stored = this.assets.get(scope)?.get(hash);
    if (!stored || (await sha256Hex(stored)) !== hash) return null;
    return copyBytes(stored);
  }
  async readRoom(scope: string): Promise<RoomOutbox | null> {
    assertScopeId(scope);
    const raw = this.rooms.get(scope);
    return raw === undefined ? null : parseRoomOutbox(raw, scope);
  }
  async writeRoom(record: RoomOutbox): Promise<void> {
    const valid = validateRoomOutbox(record);
    this.rooms.set(valid.scope, JSON.stringify(valid));
  }
  async remove(id: string) { this.scopes.delete(id); this.assets.delete(id); this.rooms.delete(id); }
  async size(id: string) {
    const s = this.scopes.get(id);
    const assetBytes = [...(this.assets.get(id)?.values() ?? [])].reduce((n, b) => n + b.byteLength, 0);
    if (!s) return assetBytes;
    const sum = (m: Map<number, string>) => [...m.values()].reduce((n, t) => n + t.length, 0);
    return sum(s.snapshots) + sum(s.segments) + [...s.broken.values()].reduce((n, m) => n + sum(m), 0) + JSON.stringify(s.meta).length + (s.workspace?.length ?? 0) + (s.chats?.length ?? 0) + assetBytes;
  }
  async estimate() { return null; }

  /** For tests: the segment files, by first version. */
  segments(id: string): number[] { return [...(this.scopes.get(id)?.segments.keys() ?? [])].sort((a, b) => a - b); }
  snapshots(id: string): number[] { return [...(this.scopes.get(id)?.snapshots.keys() ?? [])].sort((a, b) => a - b); }
  broken(id: string): number { return this.scopes.get(id)?.broken.size ?? 0; }
}

// ---- OPFS -----------------------------------------------------------------

/** OPFS with writable files: Chromium, and WebKit (Safari, the native
 *  build's WKWebView) where `createWritable` exists; older WebKit has the
 *  directory but not the writer, and gets an unsaved page instead. */
export function opfsAvailable(): boolean {
  return typeof navigator !== 'undefined' && typeof navigator.storage?.getDirectory === 'function'
    && typeof FileSystemFileHandle !== 'undefined' && typeof FileSystemFileHandle.prototype.createWritable === 'function';
}

const opfsAssetWrites = new WeakMap<FileSystemDirectoryHandle, Map<string, Promise<void>>>();
function assetWriteMap(root: FileSystemDirectoryHandle): Map<string, Promise<void>> {
  let map = opfsAssetWrites.get(root);
  if (!map) opfsAssetWrites.set(root, map = new Map());
  return map;
}
function withAssetLock<T>(scope: string, hash: string, work: () => Promise<T>): Promise<T> {
  const locks = typeof navigator !== 'undefined' ? navigator.locks : undefined;
  return typeof locks?.request === 'function' ? locks.request(`iron-asset-${scope}-${hash}`, work) : work();
}

export class OpfsScopeStorage implements ScopeStorage {
  readonly kind = 'opfs' as const;
  private rootDir: Promise<FileSystemDirectoryHandle> | null = null;
  private persistAsked = false;

  constructor(private getDirectory?: () => Promise<FileSystemDirectoryHandle>) {}

  private openRoot(create: boolean): Promise<FileSystemDirectoryHandle> {
    const open = this.getDirectory ?? (() => navigator.storage.getDirectory());
    return open().then(d => d.getDirectoryHandle('iron', { create }));
  }
  private root(): Promise<FileSystemDirectoryHandle> {
    this.rootDir ??= this.openRoot(true).catch(err => { this.rootDir = null; throw err; });
    return this.rootDir;
  }
  private async scopesDir() { return (await this.root()).getDirectoryHandle('scopes', { create: true }); }
  private async scopeDir(id: string, create = false): Promise<FileSystemDirectoryHandle | null> {
    try { return await (await this.scopesDir()).getDirectoryHandle(id, { create }); } catch { return null; }
  }
  private async logDir(dir: FileSystemDirectoryHandle) { return dir.getDirectoryHandle('log', { create: true }); }

  private async write(dir: FileSystemDirectoryHandle, name: string, text: string) {
    const file = await dir.getFileHandle(name, { create: true });
    // A writable commits atomically on close (a swap file until then).
    const w = await file.createWritable();
    await w.write(text);
    await w.close();
  }
  private async readText(dir: FileSystemDirectoryHandle, name: string): Promise<string | null> {
    try { return await (await (await dir.getFileHandle(name)).getFile()).text(); } catch { return null; }
  }
  private async readBytes(file: FileSystemFileHandle): Promise<Uint8Array<ArrayBuffer> | null> {
    try { return new Uint8Array(await (await file.getFile()).arrayBuffer()); } catch { return null; }
  }
  private async writeAsset(root: FileSystemDirectoryHandle, scope: string, hash: string, data: Uint8Array<ArrayBuffer>): Promise<void> {
    const scopes = await root.getDirectoryHandle('scopes', { create: true });
    const dir = await scopes.getDirectoryHandle(scope, { create: true });
    const assets = await dir.getDirectoryHandle('assets', { create: true });
    let existed = false;
    const existing = await assets.getFileHandle(hash).then(f => { existed = true; return this.readBytes(f); }, () => null);
    if (existing && bytesEqual(existing, data)) return;
    const w = await (await assets.getFileHandle(hash, { create: true })).createWritable();
    try { await w.write(data); await w.close(); }
    catch (err) {
      await w.abort().catch(() => {});
      if (!existed) await assets.removeEntry(hash).catch(() => {});
      throw err;
    }
  }
  private async names(dir: FileSystemDirectoryHandle): Promise<{ name: string; kind: string }[]> {
    const out: { name: string; kind: string }[] = [];
    for await (const [name, handle] of (dir as any).entries() as AsyncIterable<[string, FileSystemHandle]>) out.push({ name, kind: handle.kind });
    return out;
  }
  // The room journal shares this directory but has a separate lifecycle.
  private async segments(log: FileSystemDirectoryHandle) {
    return (await this.names(log))
      .map(e => ({ name: e.name, v: OpfsScopeStorage.versionOf(e.name, '', '.ndjson') }))
      .filter((e): e is { name: string; v: number } => e.v !== null)
      .sort((a, b) => a.v - b.v);
  }
  private static versionOf(name: string, prefix: string, suffix: string): number | null {
    if (!name.startsWith(prefix) || !name.endsWith(suffix)) return null;
    const n = Number(name.slice(prefix.length, name.length - suffix.length));
    return Number.isInteger(n) ? n : null;
  }

  async list(): Promise<ScopeMeta[]> {
    const out: ScopeMeta[] = [];
    const dir = await this.scopesDir();
    for (const { name, kind } of await this.names(dir)) {
      if (kind !== 'directory') continue;
      const text = await this.readText(await dir.getDirectoryHandle(name), 'meta.json');
      if (text && parses(text)) out.push(JSON.parse(text));
    }
    return out.sort((a, b) => b.modified - a.modified);
  }
  async last(): Promise<string | null> {
    const text = await this.readText(await this.root(), 'index.json');
    const id = text && parses(text) ? JSON.parse(text).last : null;
    return typeof id === 'string' && (await this.scopeDir(id)) ? id : null;
  }
  async setLast(id: string) { await this.write(await this.root(), 'index.json', JSON.stringify({ last: id })); }

  async create(meta: ScopeMeta, snapshot: string, version: number) {
    const dir = (await this.scopeDir(meta.id, true))!;
    await this.write(dir, `snapshot-${pad(version)}.json`, snapshot);
    await this.write(dir, 'meta.json', JSON.stringify(meta));
    await this.logDir(dir);
    // Ask once that the browser not evict scopes under storage pressure.
    if (!this.persistAsked) { this.persistAsked = true; void navigator.storage?.persist?.().catch(() => {}); }
  }

  async read(id: string): Promise<StoredScope | null> {
    const dir = await this.scopeDir(id);
    if (!dir) return null;
    const metaText = await this.readText(dir, 'meta.json');
    if (!metaText || !parses(metaText)) return null;
    const snaps = (await this.names(dir))
      .map(e => ({ name: e.name, v: OpfsScopeStorage.versionOf(e.name, 'snapshot-', '.json') }))
      .filter((e): e is { name: string; v: number } => e.v !== null)
      .sort((a, b) => b.v - a.v);
    let snapshot: string | null = null, version = 0;
    for (const s of snaps) {
      const text = await this.readText(dir, s.name);
      if (text && parses(text)) { snapshot = text; version = s.v; break; }
    }
    if (snapshot === null) return null;
    const log = await this.logDir(dir);
    const segs = await this.segments(log);
    const out: string[] = [];
    let logBytes = 0;
    for (const s of segs) {
      const text = (await this.readText(log, s.name)) ?? '';
      logBytes += text.length;
      out.push(...lines(text));
    }
    return { meta: JSON.parse(metaText), snapshot, version, log: out, logBytes, workspace: await this.readText(dir, 'workspace.json') };
  }

  async append(id: string, first: number, ndjson: string) {
    const dir = await this.scopeDir(id);
    if (dir) await this.write(await this.logDir(dir), `${pad(first)}.ndjson`, ndjson);
  }

  replaceSnapshot(id: string, snapshot: string, version: number) {
    return this.compact(id, snapshot, version, true);
  }
  async compact(id: string, snapshot: string, version: number, replace = false) {
    const dir = await this.scopeDir(id);
    if (!dir) return;
    await this.write(dir, `snapshot-${pad(version)}.json`, snapshot);
    for (const { name } of await this.names(dir)) {
      const v = OpfsScopeStorage.versionOf(name, 'snapshot-', '.json');
      if (v !== null && v !== version && (replace || v < version)) await dir.removeEntry(name);
    }
    const log = await this.logDir(dir);
    for (const { name, v } of await this.segments(log)) {
      if (replace || v <= version) await log.removeEntry(name);
    }
  }

  async setAside(id: string) {
    const dir = await this.scopeDir(id);
    if (!dir) return;
    const log = await this.logDir(dir);
    const entries = await this.segments(log);
    if (entries.length === 0) return;
    const broken = await dir.getDirectoryHandle(`log-broken-${Date.now()}`, { create: true });
    for (const { name } of entries) {
      const text = await this.readText(log, name);
      if (text !== null) await this.write(broken, name, text);
      await log.removeEntry(name).catch(() => {});
    }
  }

  async writeMeta(meta: ScopeMeta) {
    const dir = await this.scopeDir(meta.id);
    if (dir) await this.write(dir, 'meta.json', JSON.stringify(meta));
  }

  async writeWorkspace(id: string, json: string) {
    const dir = await this.scopeDir(id);
    if (dir) await this.write(dir, 'workspace.json', json);
  }

  async readChats(id: string) {
    const dir = await this.scopeDir(id);
    return dir ? this.readText(dir, 'chats.json') : null;
  }

  async writeChats(id: string, json: string) {
    const dir = await this.scopeDir(id);
    if (dir) await this.write(dir, 'chats.json', json);
  }

  async putAsset(scope: string, bytes: Uint8Array): Promise<string> {
    assertScopeId(scope);
    const data = copyBytes(bytes);
    const hash = await sha256Hex(data);
    const root = await this.root();
    const writes = assetWriteMap(root);
    const key = `${scope}/${hash}`;
    const inflight = writes.get(key);
    if (inflight) { await inflight; return hash; }
    const task = withAssetLock(scope, hash, () => this.writeAsset(root, scope, hash, data))
      .finally(() => { if (writes.get(key) === task) writes.delete(key); });
    writes.set(key, task);
    await task;
    return hash;
  }

  async assetHashes(scope: string) {
    assertScopeId(scope);
    const dir = await this.scopeDir(scope);
    if (!dir) return [];
    try {
      const entries = await this.names(await dir.getDirectoryHandle('assets'));
      return entries.filter(e => e.kind === 'file' && ASSET_HASH_RE.test(e.name)).map(e => e.name);
    } catch (error) { if (isNotFound(error)) return []; throw error; }
  }
  async getAsset(scope: string, hash: string): Promise<Uint8Array | null> {
    assertScopeId(scope);
    assertAssetHash(hash);
    const root = this.rootDir ? await this.rootDir.catch(() => null) : await this.openRoot(false).catch(() => null);
    if (!root) return null;
    const inflight = opfsAssetWrites.get(root)?.get(`${scope}/${hash}`);
    if (inflight) await inflight.catch(() => {});
    const file = await root.getDirectoryHandle('scopes')
      .then(s => s.getDirectoryHandle(scope))
      .then(d => d.getDirectoryHandle('assets'))
      .then(a => a.getFileHandle(hash))
      .catch(() => null);
    const bytes = file ? await this.readBytes(file) : null;
    return bytes && (await sha256Hex(bytes)) === hash ? bytes : null;
  }

  async readRoom(scope: string): Promise<RoomOutbox | null> {
    assertScopeId(scope);
    let root: FileSystemDirectoryHandle;
    try { root = this.rootDir ? await this.rootDir : await this.openRoot(false); }
    catch (err) { if (isNotFound(err)) return null; throw err; }
    let file: FileSystemFileHandle;
    try {
      const scopes = await root.getDirectoryHandle('scopes');
      const dir = await (await scopes.getDirectoryHandle(scope)).getDirectoryHandle('log');
      file = await dir.getFileHandle('pending.json');
    } catch (err) {
      if (isNotFound(err)) return null;
      throw err;
    }
    // Fatal decoding: invalid UTF-8 is corruption, not text to repair.
    const text = new TextDecoder('utf-8', { fatal: true }).decode(await (await file.getFile()).arrayBuffer());
    return parseRoomOutbox(text, scope);
  }

  async writeRoom(record: RoomOutbox): Promise<void> {
    const valid = validateRoomOutbox(record);
    const json = JSON.stringify(valid);
    const dir = await this.logDir(await (await this.scopesDir()).getDirectoryHandle(valid.scope, { create: true }));
    let existed = false;
    try { await dir.getFileHandle('pending.json'); existed = true; }
    catch (err) { if (!isNotFound(err)) throw err; }
    const file = await dir.getFileHandle('pending.json', { create: true });
    let w: FileSystemWritableFileStream | null = null;
    let closing = false;
    try {
      w = await file.createWritable();
      await w.write(json);
      closing = true;
      await w.close();
    } catch (err) {
      if (w) await w.abort().catch(() => {});
      if (!existed && (!closing || (await file.getFile().then(f => f.size, () => -1)) === 0)) {
        await dir.removeEntry('pending.json').catch(() => {});
      }
      throw err;
    }
  }

  async remove(id: string) {
    await (await this.scopesDir()).removeEntry(id, { recursive: true }).catch(() => {});
  }

  async size(id: string): Promise<number> {
    const dir = await this.scopeDir(id);
    if (!dir) return 0;
    const walk = async (d: FileSystemDirectoryHandle): Promise<number> => {
      let n = 0;
      for await (const [, handle] of (d as any).entries() as AsyncIterable<[string, FileSystemHandle]>) {
        if (handle.kind === 'file') n += (await (handle as FileSystemFileHandle).getFile()).size;
        else n += await walk(handle as FileSystemDirectoryHandle);
      }
      return n;
    };
    return walk(dir);
  }

  async estimate() {
    try {
      const e = await navigator.storage.estimate();
      return { usage: e.usage ?? 0, quota: e.quota ?? 0 };
    } catch {
      return null;
    }
  }
}
