/**
 * The open scope, kept durable (plans/specs/scopes.md §4): boot opens the
 * last scope (or makes one from the demo), every committed transaction goes
 * to the log in batches, and the log is compacted into a fresh snapshot when
 * it grows, when the feed reports a gap, and when switching scopes.
 *
 * The engine provides the snapshot (`save`) and the transactions
 * (`scope_log`); storage is a `ScopeStorage`. One tab writes a scope at a
 * time, under a Web Lock; another tab opens it read-only. Plain TypeScript
 * (no runes) so it runs under `bun test`; the document client mirrors its
 * state into reactive fields through `onChange`.
 */
import type { DocumentCommand } from './protocol.generated';
import { newScopeId, snapshotVersion, type ScopeMeta, type ScopeStorage, type StoredScope } from './scope_storage';
import { checkImages, packScopeFile, unpackScopeFile } from './scope_archive';
import { remoteScopes, type ScopeInfo } from './remote_scopes';
import { LiveRoom, ScopeDownloadError, type RoomExchangeReply, type RoomOpenReply } from './live_room';

export type { ScopeInfo, RoomOpenReply, RoomExchangeReply };

export interface ScopeOpenReply {
  version: number;
  replayed: number;
  skipped: number;
  failed: { index: number; message: string } | null;
}

export type ScopeLogReply =
  | { pending: true }
  | { pending: false; scope: string | null; version: number; gap: boolean; ndjson: string; count: number };

export type ScopeCommand = Extract<DocumentCommand, {
  op:
    | 'scope_info'
    | 'scope_open'
    | 'scope_assign'
    | 'scope_template'
    | 'scope_log'
    | 'scope_freeze'
    | 'image_assets'
    | 'room_open'
    | 'room_exchange'
    | 'clear_peers';
}>;

export interface ScopeReplyMap {
  scope_info: ScopeInfo;
  scope_open: ScopeOpenReply;
  scope_assign: { scope: string | null };
  scope_template: { snapshot: string };
  scope_log: ScopeLogReply;
  scope_freeze: { frozen: boolean };
  image_assets: string[];
  room_open: RoomOpenReply;
  room_exchange: RoomExchangeReply;
  clear_peers: Record<string, never>;
}

export type ScopeReply<C extends ScopeCommand> = ScopeReplyMap[C['op']];

export interface ScopeEngine {
  /** A typed scope/room document command, its JSON reply parsed. */
  command<C extends ScopeCommand>(command: C): Promise<ScopeReply<C>>;
  save(): Promise<string>;
  installed?(): Promise<void>;
}

/** A handoff request asks the holder to drain and release. Never steal
 *  a lock from underneath a pending write. A closed tab releases automatically. */
export interface ScopeLocks {
  acquire(name: string, handoff: () => void, takeover?: boolean): Promise<(() => void) | null>;
}

export function webLocks(): ScopeLocks | null {
  const locks = typeof navigator !== 'undefined' ? navigator.locks : undefined;
  if (!locks) return null;
  return {
    acquire: (name, handoff, takeover = false) => new Promise((resolve, reject) => {
      const channel = new BroadcastChannel(name);
      const options: LockOptions = takeover ? { signal: AbortSignal.timeout(10000) } : { ifAvailable: true };
      void locks.request(name, options, lock => {
        if (!lock) { channel.close(); resolve(null); return; }
        channel.onmessage = () => handoff();
        return new Promise<void>(release => resolve(() => { channel.close(); release(); }));
      }).catch(() => { channel.close(); reject(new Error('Could not transfer this document. Close the other tab and retry.')); });
      if (takeover) channel.postMessage('handoff');
    }),
  };
}

export interface ScopeState {
  room?: 'cached' | 'live' | 'sending' | 'offline' | 'recovering' | 'stopped';
  current: ScopeMeta | null;
  readOnly: boolean;
  notice: string;
  storage: 'opfs' | 'memory' | 'off';
}

export type EngineAccess = 'unconfirmed' | 'writable' | 'frozen';

export interface ScopeWritabilityInput {
  hasScope: boolean;
  remote: boolean;
  paused: boolean;
  ownsLock: boolean;
  engineAccess: EngineAccess;
  roomWritable: boolean;
}

/** Single decision for effective scope writability: every write guard and
 *  reported `ScopeState.readOnly` derives from this function. */
export function isScopeWritable(input: ScopeWritabilityInput): boolean {
  if (!input.hasScope || input.paused || !input.ownsLock) return false;
  if (input.engineAccess !== 'writable') return false;
  if (input.remote) return input.roomWritable;
  return true;
}

export class Scopes {
  /** When the log is long enough to fold into a snapshot (§4.2). */
  compactAt = { transactions: 2000, bytes: 2 * 1024 * 1024 };
  /** The longest a committed transaction waits to be written. */
  batchMs = 500;
  onChange: (state: ScopeState) => void = () => {};
  /** A scope is open and its document installed in the engine: the dock
   *  shows its saved layout (`workspace`, null for none yet). Called for
   *  every open, new scope and switch (scopes.md phase 4). */
  onOpened: (meta: ScopeMeta, workspace: string | null) => void = () => {};

  private current: ScopeMeta | null = null;
  private notice = '';
  private release: (() => void) | null = null;
  /** Engine write permission confirmed for the active installation generation. */
  private engineAccess: EngineAccess = 'unconfirmed';
  /** Monotonic ownership/installation generation; invalidates stale work even on the same scope ID. */
  private generation = 0;
  /** The newest version the storage holds, in the snapshot or the log. */
  private persisted = 0;
  /** The open scope's dock layout as last saved, carried by Duplicate. */
  private workspace: string | null = null;
  private logCount = 0;
  private logBytes = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** Between an engine restart and reopening: the new engine holds the
   *  demo, which must not be written over the scope. */
  private paused = false;
  /** Storage work runs one step at a time, in order. */
  private queue: Promise<unknown> = Promise.resolve();

  constructor(private engine: ScopeEngine, private storage: ScopeStorage, private locks: ScopeLocks | null) {}

  private room: LiveRoom | null = null;
  sendPresence(frame: string) { this.room?.sendPresence(frame); }
  info() { return this.engine.command({ op: 'scope_info' }); }

  imageHashes(text: string): Promise<string[]> { return this.engine.command({ op: 'image_assets', snapshot: text }); }

  private token?: string;

  remote(token?: string) {
    return { ...remoteScopes(this, this.storage, token), join: (id: string, publishedVersion?: number) => this.serial(() => this.join(id, token, publishedVersion)) };
  }

  async putAsset(bytes: Uint8Array) {
    if (!this.current || !this.isWritable()) throw new Error('No writable scope');
    return this.current.remote ? this.remote(this.token).assets.upload(this.current.id, bytes)
      : this.storage.putAsset(this.current.id, bytes);
  }

  async getAsset(hash: string) {
    if (!this.current) return null;
    return this.current.remote ? this.remote(this.token).assets.read(this.current.id, hash)
      : this.storage.getAsset(this.current.id, hash);
  }

  private async join(id: string, token?: string, publishedVersion?: number, held?: () => void) {
    if (!this.locks || this.paused) throw new Error('A shared scope needs an active editor and Web Locks');
    const same = this.current?.id === id;
    const release = held ?? (same && this.release ? this.release : await this.acquire(id));
    if (!release) throw new Error('Scope already open in another tab');
    try {
      if (this.room) {
        await this.room.exchange();
        if (!this.room.synced) throw new Error('Wait for sync or duplicate the document to keep unconfirmed edits.');
      }
      await this.drain();
      const { schema, scope, version, busy } = await this.info();
      if (publishedVersion !== undefined && (scope !== id || version !== publishedVersion))
        throw new Error('The document changed during publication. The local edits are intact. Duplicate to share the revised version.');
      if (busy) throw new Error('Finish the current gesture before switching scopes');
      const stored = await this.storage.read(id);
      if (stored && !stored.meta.remote && publishedVersion === undefined) {
        if (!same || !await this.remote(token).matches(id, await this.engine.save()))
          throw new Error('Joining would replace a local document. Duplicate it before joining.');
      }
      const now = Date.now();
      const meta: ScopeMeta = { ...(stored?.meta ?? { id, name: id, created: now }), modified: now, remote: true };
      const room = new LiveRoom(this.engine, this.storage, work => this.serial(work), notice => {
        if (this.room !== room) return;
        // A failed exchange or stop fences immediately. Only an installed engine
        // can grant editing again, never a socket status transition.
        if (!room.writable) this.engineAccess = 'frozen';
        if (notice) this.notice = notice;
        this.emit();
      }, async () => {
        if (this.room !== room) throw new Error('Document changed during installation');
        await this.confirmInstallation(id);
        if (this.room !== room || !room.writable) return;
        // Reconciliation starts a new local version sequence, possibly below the old cache.
        const snapshot = await this.engine.save();
        const local = snapshotVersion(snapshot);
        if (stored || await this.storage.read(id)) {
          await this.storage.replaceSnapshot(id, snapshot, local);
          await this.storage.writeMeta(this.current!);
        } else await this.storage.create(meta, snapshot, local);
        if (!held) await this.storage.setLast(id);
        this.persisted = local;
        this.logCount = this.logBytes = 0;
      }, token, () => {
        if (this.room !== room) return;
        this.generation++;
        this.engineAccess = 'unconfirmed';
        this.emit();
      });
      const prior = this.current;
      const priorGen = this.generation;
      const hadLock = same && this.release === release;
      const receipt = await room.join(id, schema, scope, version, async () => {
        if (this.paused || this.current !== prior || this.generation !== priorGen || (hadLock && this.release !== release))
          throw new Error('Scope open interrupted');
      }, () => {
        this.room?.close();
        if (this.release !== release) this.release?.();
        this.release = release;
        this.generation++;
        this.engineAccess = 'unconfirmed';
        this.current = meta;
        this.room = room;
        this.token = token;
        this.workspace = stored?.workspace ?? null;
        this.emit();
      });
      this.onOpened(meta, this.workspace);
      return receipt;
    } catch (error) {
      if (this.release !== release) release();
      throw error;
    }
  }

  private ownsLock(): boolean {
    return this.locks === null || this.release !== null;
  }

  private isWritable(): boolean {
    return isScopeWritable({
      hasScope: this.current !== null,
      remote: !!this.current?.remote,
      paused: this.paused,
      ownsLock: this.ownsLock(),
      engineAccess: this.engineAccess,
      roomWritable: this.room?.writable ?? false,
    });
  }

  private roomState(): ScopeState['room'] {
    if (this.room) return this.room.status;
    return this.current?.remote && this.release ? 'cached' : undefined;
  }

  state(): ScopeState {
    return {
      current: this.current && { ...this.current },
      readOnly: this.current !== null && !this.isWritable(),
      notice: this.notice,
      storage: this.storage.kind,
      room: this.roomState(),
    };
  }
  private emit() { this.onChange(this.state()); }
  private serial<T>(work: () => Promise<T>): Promise<T> {
    const next = this.queue.then(work, work);
    this.queue = next.catch(() => {});
    return next;
  }
  private lockName(id: string) { return `iron-scope-${id}`; }

  /**
   * Open what the page's URL names (`route.ts`): a stored scope, a new one
   * (`demo`: let `prepare` finish the demo the engine opened, and make a
   * scope of it; `empty`: the empty template), or the last scope (with
   * none, a new demo). `'opened'` means the document now comes from
   * storage, so the caller adds nothing to it; `'missing'` that the scope
   * named does not exist (nothing was opened).
   */
  boot(prepare: () => Promise<void>, target: { file: File } | { open: string } | { create: 'empty' | 'demo' } | { last: true } = { last: true }): Promise<'opened' | 'created' | 'missing'> {
    return this.serial(async () => {
      this.paused = false;
      if ('file' in target) {
        const file = await unpackScopeFile(await target.file.text());
        await this.adopt(file.document, target.file.name.replace(/\.json$/i, ''), null, false, file.images);
        return 'created' as const;
      }
      if ('create' in target) {
        if (target.create === 'empty') {
          const { snapshot } = await this.engine.command({ op: 'scope_template', kind: 'empty' });
          await this.adopt(snapshot, 'Untitled');
        } else {
          await prepare();
          await this.createFromOpen('Demo');
        }
        return 'created' as const;
      }
      const id = 'open' in target ? target.open : await this.storage.last();
      const stored = id ? await this.storage.read(id) : null;
      if (stored) {
        await this.openStored(stored);
        return 'opened' as const;
      }
      if ('open' in target) {
        if (id && this.locks && this.storage.kind === 'opfs') {
          try { await this.join(id); return 'opened' as const; }
          catch (error) {
            if (this.room || !(error instanceof ScopeDownloadError) || error.status !== 404) throw error;
          }
        }
        return 'missing' as const;
      }
      await prepare();
      await this.createFromOpen('Demo');
      return 'created' as const;
    });
  }

  /** Leave the open scope (to the scopes page): everything written and
   *  folded into a snapshot, the lock given back. */
  close(): Promise<void> {
    return this.serial(async () => {
      await this.leave();
      this.current = null;
      this.emit();
    });
  }

  /** Whether a scope is open: a restarted engine reopens it (`reopen`). */
  get active(): boolean {
    return this.current !== null;
  }

  canRestart(): boolean {
    if (!this.room || this.room.synced) return true;
    this.notice = 'Settings saved. Open a local document or duplicate this room before restarting.';
    this.emit();
    return false;
  }

  /** The engine is being replaced: write nothing until `reopen`. */
  pause() {
    this.room?.close();
    this.room = null;
    this.paused = true;
    this.generation++;
    this.engineAccess = 'unconfirmed';
    if (this.timer) { clearTimeout(this.timer); this.timer = null; }
    if (this.current) this.emit();
  }

  /** Open the current scope again in a new engine (a settings restart),
   *  from storage, which `flush` brought up to date before the restart. */
  reopen(): Promise<void> {
    return this.serial(async () => {
      this.paused = false;
      if (!this.current) return;
      const stored = await this.storage.read(this.current.id);
      if (stored) await this.openStored(stored, true);
      else {
        this.release?.();
        this.release = null;
        this.generation++;
        this.engineAccess = 'unconfirmed';
        this.current = null;
        this.emit();
      }
    });
  }

  /** A committed change happened (`stateChanged`): write it soon. */
  changed(version: number) {
    this.room?.changed(version);
    if (!this.isWritable() || version <= this.persisted || this.timer) return;
    this.timer = setTimeout(() => { this.timer = null; void this.flush(); }, this.batchMs);
  }

  /** Write what is newer than the storage now (page hidden, restart). */
  flush(): Promise<void> {
    if (this.timer) { clearTimeout(this.timer); this.timer = null; }
    return this.serial(async () => {
      await this.room?.exchange();
      await this.drain();
    });
  }

  /** Open a saved document as a new scope (D4): it gets a fresh id. */
  importText(text: string, name: string, images?: Map<string, Uint8Array>): Promise<void> {
    return this.serial(() => this.adopt(text, name, null, false, images));
  }

  async importFile(text: string, name: string) {
    const file = await unpackScopeFile(text);
    return this.importText(file.document, name, file.images);
  }

  exportFile() {
    return this.serial(async () => {
      const { name, text } = await this.capture();
      return { name, text: await packScopeFile(text, await this.imageHashes(text), hash => this.getAsset(hash)) };
    });
  }

  // ---- the scope menu (§6) ---------------------------------------------

  /** Every stored scope, most recently modified first, with its size. */
  async list(): Promise<(ScopeMeta & { bytes: number })[]> {
    const metas = await this.storage.list();
    const out = await Promise.all(metas.map(async m => ({ ...m, bytes: await this.storage.size(m.id) })));
    return out.sort((a, b) => b.modified - a.modified);
  }

  estimate() {
    return this.storage.estimate();
  }

  /** A new scope from a template (`scope_template`): `empty` or `demo`. */
  create(kind: 'empty' | 'demo', name = kind === 'demo' ? 'Demo' : 'Untitled'): Promise<void> {
    return this.serial(async () => {
      const { snapshot } = await this.engine.command({ op: 'scope_template', kind });
      await this.adopt(snapshot, name);
    });
  }

  /** Switch to a stored scope: the open one is written and compacted first. */
  open(id: string): Promise<void> {
    return this.serial(async () => {
      if (this.current?.id === id) {
        if (!this.current.remote) return;
        if (this.room) {
          await this.room.exchange();
          if (!this.room.synced) throw new Error('Wait for sync or duplicate the document to keep unconfirmed edits.');
          return;
        }
        if (this.state().room === 'cached') {
          await this.join(id, this.token);
          return;
        }
      }
      const stored = await this.storage.read(id);
      if (!stored) throw new Error(`no scope ${id}`);
      await this.leave();
      await this.openStored(stored);
    });
  }

  rename(name: string): Promise<void> {
    return this.serial(async () => {
      const trimmed = name.trim();
      if (!this.current || !this.isWritable() || !trimmed || trimmed === this.current.name) return;
      this.current = { ...this.current, name: trimmed, modified: Date.now() };
      await this.storage.writeMeta(this.current);
      this.emit();
    });
  }

  /** A copy of the open scope under a new id, which becomes the open one. */
  duplicate(): Promise<void> {
    return this.serial(async () => {
      if (!this.current) return;
      const { text: snapshot, name: original } = await this.capture();
      const name = original + ' copy';
      await this.adopt(snapshot, name, this.workspace, true);
    });
  }

  /** Save the dock layout with the open scope. A read-only tab saves
   *  nothing: the tab holding the scope owns its layout too. */
  saveWorkspace(json: string): Promise<void> {
    if (!this.current || !this.isWritable()) return Promise.resolve();
    const id = this.current.id;
    this.workspace = json;
    return this.writeOwned(id, () => this.storage.writeWorkspace(id, json));
  }

  /** The open scope's saved chats (`chats.json`), with its id; null with
   *  no scope open. */
  readChats(): Promise<{ id: string; json: string | null } | null> {
    if (!this.current) return Promise.resolve(null);
    const id = this.current.id;
    return this.serial(async () => ({ id, json: await this.storage.readChats(id) }));
  }

  /** Save chats with scope `id`, if it is still the open one. A read-only
   *  tab saves nothing, as with the layout. */
  saveChats(id: string, json: string): Promise<void> {
    if (this.current?.id !== id || !this.isWritable()) return Promise.resolve();
    return this.writeOwned(id, () => this.storage.writeChats(id, json));
  }

  private writeOwned(id: string, write: () => Promise<void>) {
    const owner = this.generation;
    return this.serial(async () => {
      if (this.current?.id === id && this.generation === owner && this.isWritable()) await write();
    });
  }

  /** Delete a scope; it cannot be undone. Deleting the open one opens the
   *  most recent other, or a new empty scope when none is left. A scope open
   *  in another tab is refused. */
  remove(id: string): Promise<void> {
    return this.serial(async () => {
      const isCurrent = this.current?.id === id;
      if (isCurrent) {
        if (!this.isWritable()) {
          throw new Error(this.ownsLock() ? 'cannot delete a read-only document' : 'open in another tab: delete it there');
        }
        await this.leave();
        if (this.timer) { clearTimeout(this.timer); this.timer = null; }
        this.release = null;
        this.current = null;
      } else {
        await new ScopeLibrary(this.storage, this.locks).remove(id);
        this.emit();
        return;
      }
      await this.storage.remove(id);
      const rest = await this.storage.list();
      const next = rest.sort((a, b) => b.modified - a.modified)[0];
      const stored = next ? await this.storage.read(next.id) : null;
      if (stored) {
        await this.openStored(stored);
      } else {
        const { snapshot } = await this.engine.command({ op: 'scope_template', kind: 'empty' });
        await this.adopt(snapshot, 'Untitled');
      }
    });
  }

  /** The same eligibility rule for portable files, copies and publication.
   * A cache is not an accepted server base. Never apply the outbox to it twice. */
  private async capture() {
    if (!this.current || this.paused) throw new Error('No active document');
    if (this.room && !this.room.canCapture)
      throw new Error('Reconnect to finish recovery before copying the document.');
    if (this.current.remote && !this.room) {
      const record = await this.storage.readRoom(this.current.id);
      if (record && JSON.parse(record.outbox).length)
        throw new Error('Reconnect before copying. The cache may omit pending edits.');
    }
    await this.drain();
    await this.installed();
    const text = await this.engine.save();
    return { name: this.current.name, text };
  }

  exportText() { return this.serial(() => this.capture()); }

  /** "Open here instead": take the scope from the tab holding it, and
   *  reopen it from storage, which has that tab's last writes. */
  takeOver(): Promise<void> {
    return this.serial(async () => {
      if (!this.current || this.ownsLock() || !this.locks) return;
      const id = this.current.id;
      const release = await this.acquire(id, true);
      if (!release) return;
      const stored = await this.storage.read(id).catch(error => { release(); throw error; });
      if (!stored) { release(); return; }
      this.release = release;
      this.generation++;
      try {
        await this.openStored(stored, true);
      } catch (error) {
        if (this.release === release && !this.room) {
          this.release = null;
          this.generation++;
          this.engineAccess = 'frozen';
          release();
          this.emit();
        }
        throw error;
      }
    });
  }

  /** A detached worker owns one scope for the duration of a run.
   * Acquire before reading, and never navigate the human workspace. */
  async withDocument<T>(id: string, run: () => Promise<T>, token?: string): Promise<T> {
    if (this.current || this.release || !this.locks) throw new Error('A fresh engine with Web Locks is required');
    const release = await this.acquire(id);
    if (!release) throw new Error('Document is already open for editing');
    this.release = release;
    try {
      const stored = await this.storage.read(id);
      if (stored && stored.meta.id !== id) throw new Error('Unexpected stored document');
      if (!stored || stored.meta.remote) {
        await this.serial(() => this.join(id, token, undefined, release));
      } else await this.serial(() => this.openStored(stored, true, false));
      if (!this.isWritable()) throw new Error('Document is read-only');
      try { return await run(); }
      finally {
        if (this.room) {
          const room = this.room;
          await this.flush();
          await room.confirmEdits();
        }
        await this.close();
      }
    } finally {
      this.pause();
      if (this.release === release) {
        this.release = null;
        release();
      }
    }
  }

  // ---- steps (each runs inside `serial`) -----------------------------

  private async openStored(stored: StoredScope, locked = false, remember = true) {
    const id = stored.meta.id;
    const acquired = !locked ? await this.acquire(id) : null;
    if (!locked) this.release = acquired;
    const lockOwned = this.ownsLock();
    this.generation++;
    this.engineAccess = 'unconfirmed';
    let r: ScopeOpenReply;
    try {
      r = await this.engine.command({ op: 'scope_open', id, snapshot: stored.snapshot, log: stored.log, read_only: !lockOwned || !!stored.meta.remote });
    } catch (error) {
      if (acquired && this.release === acquired) {
        this.release = null;
        this.generation++;
        acquired();
      }
      throw error;
    }
    this.current = stored.meta;
    this.persisted = r.version;
    this.logCount = r.replayed;
    this.logBytes = stored.logBytes;
    this.notice = !lockOwned ? 'Open in another tab: changes here are not saved.' : '';
    if (r.failed) {
      if (!remember) throw new Error('Incomplete document replay. Open in the editor to recover.');
      const at = `transaction ${r.failed.index + 1} of ${stored.log.length}`;
      console.warn(`[scopes] replay stopped at ${at}: ${r.failed.message}`);
      this.notice = `Some recent changes could not be restored (${at}); they were set aside.`;
    }
    if (remember && lockOwned) await this.storage.setLast(id);
    this.emit();
    if (stored.meta.remote && this.release) {
      await this.installed();
      try { await this.join(id, this.token); return; }
      catch (error) {
        if (this.room) throw error;
        this.notice = 'Showing the cached copy. Reconnect or duplicate to edit locally.';
        this.emit();
      }
    }
    await this.confirmInstallation(id);
    if (r.failed && this.isWritable()) {
      await this.storage.setAside(id);
      await this.compact();
    }
    this.workspace = stored.workspace;
    if (this.current?.id === id) this.onOpened(stored.meta, stored.workspace);
  }

  private async confirmInstallation(id: string) {
    const gen = this.generation;
    const owner = this.release;
    await this.installed();
    const info = await this.info();
    if (info.scope !== id || this.current?.id !== id || this.paused || owner !== this.release || gen !== this.generation)
      throw new Error('Document changed during installation');
    this.engineAccess = info.frozen || (this.room !== null && !this.room.writable) ? 'frozen' : 'writable';
    this.emit();
  }

  /** Tell the dock, once the engine holds the scope's document. */
  private async opened(meta: ScopeMeta, workspace: string | null) {
    await this.confirmInstallation(meta.id);
    this.workspace = workspace;
    if (this.current?.id === meta.id) this.onOpened(meta, workspace);
  }

  /** Make `text` a new scope and open it (inside `serial`). */
  private async adopt(text: string, name: string, workspace: string | null = null, duplicating = false, images?: Map<string, Uint8Array>) {
    const id = newScopeId();
    const now = Date.now();
    const meta: ScopeMeta = { id, name, created: now, modified: now };
    const source = duplicating ? this.current?.id : JSON.parse(text).scope;
    const hashes = await this.imageHashes(text);
    if (images) checkImages(hashes, images);
    try {
      for (const hash of hashes) {
        const bytes = images ? images.get(hash) : duplicating ? await this.getAsset(hash)
          : source ? await this.storage.getAsset(source, hash) : null;
        if (!bytes) throw new Error(`Missing image asset ${hash}`);
        await this.storage.putAsset(id, bytes);
      }
      await this.storage.create(meta, text, snapshotVersion(text));
    } catch (error) {
      await this.storage.remove(id).catch(() => {});
      throw error;
    }
    // The new copy is durable before a stopped room or a local lock is released.
    await this.leave(duplicating);
    const release = await this.acquire(id);
    const lockOwned = this.locks === null || release !== null;
    let r: ScopeOpenReply;
    try {
      r = await this.engine.command({ op: 'scope_open', id, snapshot: text, log: [], read_only: !lockOwned });
    } catch (error) {
      release?.();
      throw error;
    }
    this.release = release;
    this.generation++;
    this.engineAccess = 'unconfirmed';
    if (lockOwned) await this.storage.setLast(id);
    this.current = meta;
    this.notice = lockOwned ? '' : 'Open in another tab: changes here are not saved.';
    this.persisted = r.version;
    this.logCount = this.logBytes = 0;
    if (workspace && lockOwned) await this.storage.writeWorkspace(id, workspace);
    this.emit();
    await this.opened(meta, workspace);
  }

  private async createFromOpen(name: string) {
    const id = newScopeId();
    await this.engine.command({ op: 'scope_assign', id });
    const snapshot = await this.engine.save();
    const version = snapshotVersion(snapshot);
    const now = Date.now();
    const meta: ScopeMeta = { id, name, created: now, modified: now };
    await this.storage.create(meta, snapshot, version);
    const release = await this.acquire(id);
    const lockOwned = this.locks === null || release !== null;
    if (lockOwned) await this.storage.setLast(id);
    this.release = release;
    this.generation++;
    this.engineAccess = 'unconfirmed';
    this.current = meta;
    this.notice = lockOwned ? '' : 'Open in another tab: changes here are not saved.';
    this.persisted = version;
    this.logCount = this.logBytes = 0;
    this.emit();
    await this.opened(meta, null);
  }

  /** The engine's feed, until it has nothing newer. */
  private async drain(allowDetached = false): Promise<void> {
    if (!this.current || this.paused || !this.ownsLock()) return;
    if (!allowDetached && !this.isWritable()) return;
    const r = await this.engine.command({ op: 'scope_log', since: this.persisted });
    if (r.pending) {
      await this.installed();
      return this.drain(allowDetached);
    }
    if (r.scope !== this.current.id) {
      // A plain `load` replaced the document: it becomes this scope's
      // contents, as a new snapshot.
      await this.engine.command({ op: 'scope_assign', id: this.current.id });
      await this.compact(allowDetached);
      return;
    }
    if (r.gap) {
      // The history horizon dropped transactions we never wrote; the
      // snapshot holds the state they produced (§4.2).
      await this.compact(allowDetached);
      return;
    }
    if (!r.count) return;
    const first = r.version - r.count + 1;
    await this.storage.append(this.current.id, first, r.ndjson);
    this.persisted = r.version;
    this.logCount += r.count;
    this.logBytes += r.ndjson.length;
    if (this.logCount >= this.compactAt.transactions || this.logBytes >= this.compactAt.bytes) await this.compact(allowDetached);
  }

  /** A load is waiting for the engine's next frame; until then `save`
   *  would return the document it replaces. */
  private async installed() {
    if (this.engine.installed) return this.engine.installed();
    // Synchronous hosts finish installation on the next call.
    if ((await this.engine.command({ op: 'scope_log', since: this.persisted })).pending &&
        (await this.engine.command({ op: 'scope_log', since: this.persisted })).pending)
      throw new Error('The engine did not install the document');
  }

  ready() { this.room?.ready(); }

  private async compact(allowDetached = false) {
    if (!this.current || this.paused || !this.ownsLock()) return;
    if (!allowDetached && !this.isWritable()) return;
    await this.installed();
    const snapshot = await this.engine.save();
    const version = snapshotVersion(snapshot);
    await this.storage.compact(this.current.id, snapshot, version);
    this.current = { ...this.current, modified: Date.now() };
    await this.storage.writeMeta(this.current);
    this.persisted = version;
    this.logCount = this.logBytes = 0;
  }

  /** Before switching scopes: write everything, fold it into a snapshot,
   *  and let other tabs have it. */
  private async leave(duplicating = false) {
    if (this.room && !duplicating) {
      await this.room.exchange();
      if (!this.room.synced) throw new Error('Wait for sync or duplicate the document to keep unconfirmed edits.');
    }
    const shouldPersist = this.isWritable();
    this.room?.close();
    this.room = null;
    if (shouldPersist) {
      await this.drain(true);
      await this.compact(true);
    }
    this.release?.();
    this.release = null;
    this.generation++;
    this.engineAccess = 'unconfirmed';
  }

  private async acquire(id: string, takeover = false) {
    if (!this.locks) return null;
    const release: (() => void) | null = await this.locks.acquire(this.lockName(id), () => this.serial(async () => {
      // A queued request for a previous installation cannot revoke a new one.
      if (!release || this.release !== release || this.current?.id !== id || this.paused) return;
      if (!this.current.remote && this.engineAccess !== 'writable') {
        this.notice = 'The previous save failed. Duplicate this document to preserve edits before transferring it.';
        this.emit();
        return;
      }
      if (this.room && !this.room.synced) {
        this.notice = 'Finish syncing or duplicate before transferring this document.';
        this.emit();
        return;
      }
      if (this.timer) { clearTimeout(this.timer); this.timer = null; }
      const shouldDrain = this.isWritable();
      await this.engine.command({ op: 'scope_freeze', id, client: null });
      this.engineAccess = 'frozen';
      try {
        await this.room?.exchange();
        if (this.room && !this.room.synced) throw new Error('Finish syncing or duplicate before transferring this document.');
        if (shouldDrain) await this.drain(true);
      } catch (error) {
        const notice = `Transfer failed. Duplicate to preserve unsaved edits. ${error}`;
        if (this.room) this.room.stop(notice);
        else {
          this.notice = notice;
          this.emit();
        }
        return;
      }
      this.room?.close();
      this.room = null;
      this.release = null;
      this.generation++;
      this.engineAccess = 'frozen';
      this.notice = 'Opened in another tab. This copy is read-only.';
      release();
      this.emit();
    }).catch(error => { this.notice = String(error); this.emit(); }), takeover);
    return release;
  }
}

/**
 * The scopes page's operations (route.ts, scopes.md §10.2): storage only, no
 * engine, so the page loads without the wasm. A scope opened in another tab
 * holds its Web Lock, and is not deleted from here. Making a scope from a
 * template and exporting one with unreplayed log need the engine: the page
 * opens the app for those (`?new=`, `?export`).
 */
export class ScopeLibrary {
  constructor(private storage: ScopeStorage, private locks: ScopeLocks | null) {}

  /** Every stored scope, most recently modified first, with its size. */
  async list(): Promise<(ScopeMeta & { bytes: number })[]> {
    const metas = await this.storage.list();
    const out = await Promise.all(metas.map(async m => ({ ...m, bytes: await this.storage.size(m.id) })));
    return out.sort((a, b) => b.modified - a.modified);
  }

  estimate() {
    return this.storage.estimate();
  }

  async rename(id: string, name: string): Promise<void> {
    const trimmed = name.trim();
    const meta = (await this.storage.list()).find(m => m.id === id);
    if (!meta || !trimmed || trimmed === meta.name) return;
    await this.storage.writeMeta({ ...meta, name: trimmed, modified: Date.now() });
  }

  /** Whether another tab has the scope open. */
  async busy(id: string): Promise<boolean> {
    if (!this.locks) return false;
    const release = await this.locks.acquire(`iron-scope-${id}`, () => {});
    if (!release) return true;
    release();
    return false;
  }

  async pendingDiscard(id: string) {
    const record = await this.storage.readRoom(id);
    return record && JSON.parse(record.outbox).length ? JSON.stringify(record) : null;
  }

  async remove(id: string, confirmedDiscard: string | null = null): Promise<void> {
    const release = await this.locks?.acquire(`iron-scope-${id}`, () => {});
    if (this.locks && !release) throw new Error('open in another tab: close it there first');
    try {
      // Recheck under the writer lock. Confirmation covers only the journal the user saw.
      if (await this.pendingDiscard(id) !== confirmedDiscard)
        throw new Error('Review unconfirmed edits before deleting. Reopen Delete to review them.');
      await this.storage.remove(id);
    } finally { release?.(); }
  }

}
