import { account, scopePath } from './remote_scopes';
import type { ScopeEngine, ScopeState } from './scopes';
import type { RoomOutbox, ScopeStorage } from './scope_storage';

/** Bytes queued on the socket above which presence frames are skipped. */
const PRESENCE_BACKLOG = 64 * 1024;

const SIGNED_OUT = 'You are signed out. Sign in to sync again. Edits not sent yet are kept in this browser.';

type Connection = { socket: WebSocket; frames: string[]; heartbeat: ReturnType<typeof setInterval> };

import type { RoomCommit as RoomCommitReply, RoomOpen as RoomOpenReply, Exchange as RoomExchangeReply } from './protocol.generated';
export type { RoomCommitReply, RoomOpenReply, RoomExchangeReply };

export class ScopeDownloadError extends Error {
  constructor(readonly status: number) { super('Room download failed (' + status + ')'); }
}

export class LiveRoom {
  private rejectedEdits = 0;
  private readonly changes = new EventTarget();
  status: NonNullable<ScopeState['room']> = 'offline';
  private record!: RoomOutbox;
  private connection?: Connection;
  private candidate?: WebSocket;
  private client = 0;
  private seen = 0;
  private dirty = false;
  private scheduled = false;
  private retry?: ReturnType<typeof setTimeout>;
  private deferred = false;
  private delay = 1000;
  private closed = false;
  // A failed replay can leave the store between rewind and reapplication.
  // A later network failure must not turn it into a valid rescue source.
  private requiresReload = false;
  get canCapture() { return !this.requiresReload; }
  /** Whether this room permits new local edits and journaling. */
  get writable() {
    return !this.closed && !this.requiresReload && this.status !== 'stopped' && this.status !== 'recovering';
  }

  constructor(
    private engine: ScopeEngine, private storage: ScopeStorage,
    private serial: <T>(work: () => Promise<T>) => Promise<T>,
    private onChange: (notice?: string) => void,
    private installed: (reconnect?: boolean) => Promise<void>,
    private token?: string,
    private onReinstall?: () => void,
    private viewer = false,
  ) {}

  async join(id: string, schema: number, previous: string | null, version: number,
    guard: () => Promise<void>, adopt: () => void) {
    scopePath(id);
    try {
      const stored = await this.storage.readRoom(id);
      if (stored && stored.schema !== schema) throw new Error('Room outbox schema mismatch; local edits retained');
      this.record = stored ?? { scope: id, schema, replica: crypto.randomUUID().replaceAll('-', ''), after: 0, outbox: '[]' };
      return await this.connect(previous, version, guard, adopt);
    } catch (error) {
      if (!this.client) this.close();
      else this.stop();
      throw error;
    }
  }

  private async connect(previous?: string | null, version?: number, guard?: () => Promise<void>, adopt?: () => void) {
    const { scope, schema, replica, after } = this.record;
    const url = new URL('/sync/' + scope, location.origin);
    url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    url.search = new URLSearchParams({ schema: String(schema), protocol: '2', replica, after: String(after) }).toString();
    if (this.token) url.searchParams.set('token', this.token);
    const socket = this.candidate = new WebSocket(url);
    const frames: string[] = [];
    const deadline = AbortSignal.timeout(15000);
    try {
      await new Promise<void>((resolve, reject) => {
        const fail = () => reject(new Error('Room connection failed'));
        deadline.addEventListener('abort', fail, { once: true });
        socket.onclose = event => {
          if (event.code === 1008 && this.client) this.refused();
          fail();
        };
        socket.onmessage = event => {
          frames.push(event.data);
          resolve();
        };
      });
      const response = await fetch(scopePath(scope), { signal: deadline, headers: this.token ? { Authorization: 'Bearer ' + this.token } : {}, redirect: 'error', cache: 'no-store' });
      if (!response.ok) {
        if (this.client && [401, 403, 404, 409].includes(response.status)) this.refused();
        throw new ScopeDownloadError(response.status);
      }
      const body = await response.text();
      const install = async () => {
        if (guard) await guard();
        else await this.exchange();
        if (this.closed || this.status === 'stopped' || socket.readyState !== WebSocket.OPEN || this.deferred || after !== this.record.after)
          throw new Error('Room open interrupted');
        const request = { id: scope, body, frames: frames.splice(0), previous: previous === undefined ? scope : previous, version: version ?? this.seen, after, outbox: this.record.outbox, viewer: this.viewer };
        const opening = !this.client;
        const wasRecovering = this.requiresReload;
        const reply = await this.engine.command({ op: 'room_open', request });
        this.requiresReload = false;
        this.client = reply.client;
        this.dirty = false;
        this.candidate = undefined;
        const heartbeat = setInterval(() => {
          if (this.lastPresence) this.sendPresence(this.lastPresence);
        }, 4000);
        this.connection = { socket, frames, heartbeat };
        this.delay = 1000;
        if (adopt) adopt();
        else this.onReinstall?.();
        socket.onclose = event => {
          if (this.connection?.socket !== socket) return;
          if (event.code === 1008) this.refused();
          else this.disconnected();
        };
        socket.onmessage = event => {
          frames.push(event.data);
          this.schedule();
        };
        try {
          // Only a successfully installed replica owns a journal. Persist before any push.
          if (opening) await this.storage.writeRoom(this.record);
          await this.commit(reply, this.viewer ? 'You can view this document and follow others, and not edit it.' : 'Live room. Edits are shared with everyone connected.');
          await this.installed(!adopt);
        } catch (error) {
          if (wasRecovering) this.requiresReload = true;
          this.stop();
          throw error;
        }
        if (frames.length) this.schedule();
        return { client: reply.client, version: reply.version };
      };
      // The first open already owns the scope queue. Reconnect enters it only after download.
      return await (guard ? install() : this.serial(install));
    } finally {
      this.candidate = undefined;
      if (this.connection?.socket !== socket) socket.close();
    }
  }

  private lastPresence = '';
  sendPresence(frame: string) {
    const socket = this.connection?.socket;
    if (!socket || socket.readyState !== WebSocket.OPEN) return;
    this.lastPresence = frame;
    if (socket.bufferedAmount <= PRESENCE_BACKLOG) socket.send(frame);
  }

  private clearPresence() {
    clearInterval(this.connection?.heartbeat);
    this.lastPresence = '';
    if (this.client) void this.engine.command({ op: 'clear_peers', id: this.record.scope, client: this.client }).catch(() => {});
  }

  private async journal(reply: { local: number; after: number; outbox?: string | null }) {
    this.seen = reply.local;
    if (reply.outbox != null && (reply.after !== this.record.after || reply.outbox !== this.record.outbox)) {
      const next = { ...this.record, after: reply.after, outbox: reply.outbox };
      await this.storage.writeRoom(next);
      this.record = next;
    }
  }

  private async commit(reply: RoomCommitReply, notice?: string) {
    await this.journal(reply);
    if (this.closed || this.status === 'stopped') return;
    this.rejectedEdits += reply.rejected;
    if (reply.rejected) notice = 'The server rejected an edit. The document now reflects the accepted changes.';
    const socket = this.connection?.socket;
    if (!socket || socket.readyState !== WebSocket.OPEN) {
      this.disconnected();
      return;
    }
    try { for (const push of reply.pushes) socket.send(push); }
    catch { this.disconnected(); return; }
    const status = reply.pending || this.dirty ? 'sending' : 'live';
    if (this.status !== status || notice) {
      this.status = status;
      this.notify(notice);
    }
  }

  changed(version: number) {
    if (!this.writable || version <= this.seen) return;
    this.dirty = true;
    if (this.status === 'live') { this.status = 'sending'; this.notify(); }
    this.schedule();
  }

  ready() {
    if (this.deferred) { this.deferred = false; this.schedule(); }
  }

  private schedule() {
    if (!this.writable || this.scheduled || this.deferred) return;
    this.scheduled = true;
    void this.serial(async () => {
      this.scheduled = false;
      if (this.connection?.frames.length || this.dirty || this.status === 'sending') await this.exchange();
    });
  }

  async exchange() {
    if (!this.writable) return;
    const frames = this.connection?.frames;
    const batch = frames?.splice(0, 64) ?? [];
    try {
      this.dirty = false;
      const reply = await this.engine.command({ op: 'room_exchange', id: this.record.scope, client: this.client, frames: batch });
      if (reply.deferred) {
        frames?.unshift(...batch);
        if (this.status === 'live') { this.status = 'sending'; this.notify(); }
        this.deferred = this.dirty = true;
        return;
      }
      this.deferred = false;
      if (reply.reload) {
        // The engine fenced the partially reconciled store. Resume from
        // the pre-batch cursor even if some outcomes arrived before failure.
        this.requiresReload = true;
        this.status = 'recovering';
        this.notify('Recovering shared edits. Editing resumes after reconnect.');
        await this.journal(reply);
        this.disconnected();
        return;
      }
      await this.commit(reply);
      if (frames?.length || this.dirty) this.schedule();
    } catch { this.stop(); }
  }

  private disconnected() {
    if (this.closed || this.status === 'stopped') return;
    const current = this.connection;
    this.clearPresence();
    this.connection = undefined;
    current?.socket.close();
    if (this.status !== 'offline' && !this.requiresReload) {
      this.status = 'offline';
      this.notify('Offline. Edits queue locally and sync when the connection returns.');
    }
    if (this.retry || this.candidate) return;
    this.retry = setTimeout(() => {
      this.retry = undefined;
      void this.connect().catch(async () => {
        if (await this.signedOut()) this.stop(SIGNED_OUT);
        else this.disconnected();
      });
    }, this.delay);
    this.delay = Math.min(30000, this.delay * 2);
  }

  /** The server will not have this connection. Stop, and if that is because
   *  the session ended, say what brings the document back. */
  private refused() {
    this.stop();
    void this.signedOut().then(out => { if (out && !this.closed) this.notify(SIGNED_OUT); });
  }

  /** A browser cannot tell a refused handshake from a lost network, so ask. */
  private async signedOut() {
    return !this.token && await account() === null;
  }

  stop(notice?: string) {
    if (this.closed || this.status === 'stopped') return;
    this.status = 'stopped';
    void this.engine.command({ op: 'scope_freeze', id: this.record.scope, client: this.client }).catch(() => {});
    this.clearPresence();
    this.connection?.socket.close();
    this.candidate?.close();
    clearTimeout(this.retry);
    this.notify(notice ?? (this.requiresReload
      ? 'Sync stopped during recovery. Reconnect to restore pending edits before copying.'
      : 'Sync stopped. Duplicate this document to keep unsent edits before reopening the room.'));
  }

  private notify(notice?: string) {
    this.onChange(notice);
    this.changes.dispatchEvent(new Event('change'));
  }

  /** Await the relay outside the scope queue, which processes the acknowledgement. */
  async confirmEdits() {
    if (this.status === 'sending') await new Promise<void>((resolve, reject) => {
      const changed = () => {
        if (!this.closed && this.status === 'sending') return;
        clearTimeout(timer);
        this.changes.removeEventListener('change', changed);
        resolve();
      };
      const timer = setTimeout(() => {
        this.changes.removeEventListener('change', changed);
        reject(new Error('Room acknowledgement timed out. Reopen to reconcile pending edits.'));
      }, 10_000);
      this.changes.addEventListener('change', changed);
    });
    if (!this.synced || this.rejectedEdits) throw new Error('Room edits were not confirmed. Reopen to check the shared document.');
  }

  get synced() {
    return this.status === 'live' && this.connection?.socket.readyState === WebSocket.OPEN;
  }

  close() {
    this.closed = true;
    this.changes.dispatchEvent(new Event('change'));
    clearTimeout(this.retry);
    this.clearPresence();
    this.connection?.socket.close();
    this.candidate?.close();
  }
}
