import { Presence, type PresenceLink } from './presence';
import { scopePath } from './remote_scopes';
import type { ScopeEngine, ScopeLocks, ScopeState } from './scopes';
import type { RoomOutbox, ScopeStorage } from './scope_storage';

/** Bytes queued on the socket above which presence frames are skipped. */
const PRESENCE_BACKLOG = 64 * 1024;

type Connection = { socket: WebSocket; frames: string[]; presence: PresenceLink };
type Reply = {
  local: number; pending: number; pushes: string[]; rejected: number;
  after: number; outbox: string;
};

export class LiveRoom {
  status: NonNullable<ScopeState['room']> = 'offline';
  private record!: RoomOutbox;
  private release?: () => void;
  private connection?: Connection;
  private candidate?: WebSocket;
  private client = 0;
  private seen = 0;
  private newest = 0;
  private scheduled = false;
  private retry?: ReturnType<typeof setTimeout>;
  private gesture?: ReturnType<typeof setTimeout>;
  private delay = 1000;
  private closed = false;

  constructor(
    private engine: ScopeEngine, private storage: ScopeStorage,
    private serial: <T>(work: () => Promise<T>) => Promise<T>,
    private notify: (notice?: string) => void,
    private installed: () => Promise<void>,
    private token?: string,
    private presence = new Presence(),
  ) {}

  async join(id: string, schema: number, locks: ScopeLocks | null, previous: string, version: number,
    guard: () => Promise<void>, adopt: () => void) {
    scopePath(id);
    if (!locks) throw new Error('Joining a room requires Web Locks');
    const release = await locks.acquire('iron-room-' + id, () => this.stop());
    if (!release) throw new Error('Room already open in another tab');
    this.release = release;
    try {
      const stored = await this.storage.readRoom(id);
      if (stored && stored.schema !== schema) throw new Error('Room outbox schema mismatch; local edits retained');
      this.record = stored ?? { scope: id, schema, replica: crypto.randomUUID().replaceAll('-', ''), after: 0, outbox: '[]' };
      if (!stored) await this.storage.writeRoom(this.record);
      return await this.connect(previous, version, guard, adopt);
    } catch (error) {
      if (!this.client) this.close();
      else this.stop();
      throw error;
    }
  }

  private async connect(previous?: string, version?: number, guard?: () => Promise<void>, adopt?: () => void) {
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
        socket.onclose = fail;
        // Presence is stripped from the start; peers are learnt from their
        // heartbeats once the room has opened.
        socket.onmessage = event => {
          if (Presence.frame(event.data)) return;
          frames.push(event.data);
          resolve();
        };
      });
      const response = await fetch(scopePath(scope), { signal: deadline, headers: this.token ? { Authorization: 'Bearer ' + this.token } : {}, redirect: 'error', cache: 'no-store' });
      if (!response.ok) throw new Error('Room download failed (' + response.status + ')');
      const body = await response.text();
      return await this.serial(async () => {
        if (guard) await guard();
        else await this.exchange();
        if (this.closed || this.status === 'stopped' || socket.readyState !== WebSocket.OPEN || this.gesture || after !== this.record.after)
          throw new Error('Room open interrupted');
        const reply = await this.engine.call('room_open', [scope, body, frames.splice(0), previous ?? scope, version ?? this.seen, after, this.record.outbox]);
        this.client = reply.client;
        this.newest = this.seen = reply.local;
        this.candidate = undefined;
        // The handshake's handler still strips presence until this one runs.
        // Presence never waits on sync: with a backed-up socket it is dropped.
        const presence = this.presence.attach(scope, reply.client, frame => {
          if (socket.bufferedAmount > PRESENCE_BACKLOG) return false;
          socket.send(frame);
          return true;
        });
        this.connection = { socket, frames, presence };
        this.delay = 1000;
        adopt?.();
        socket.onclose = event => {
          if (this.connection?.socket !== socket) return;
          if (event.code === 1008) this.stop();
          else this.disconnected();
        };
        socket.onmessage = event => {
          if (presence.receive(event.data)) return;
          frames.push(event.data);
          this.schedule();
        };
        try {
          await this.commit(reply, 'Live room. Edits are shared with everyone connected.');
          await this.installed();
        } catch (error) {
          this.stop();
          throw error;
        }
        if (frames.length) this.schedule();
        return { client: reply.client, version: reply.version };
      });
    } finally {
      this.candidate = undefined;
      if (this.connection?.socket !== socket) socket.close();
    }
  }

  private async commit(reply: Reply, notice?: string) {
    this.seen = reply.local;
    if (reply.after !== this.record.after || reply.outbox !== this.record.outbox) {
      const next = { ...this.record, after: reply.after, outbox: reply.outbox };
      await this.storage.writeRoom(next);
      this.record = next;
    }
    if (this.closed || this.status === 'stopped') return;
    if (reply.rejected) notice = 'The server rejected an edit. The document now reflects the accepted changes.';
    const socket = this.connection?.socket;
    if (!socket || socket.readyState !== WebSocket.OPEN) {
      this.disconnected();
      return;
    }
    try { for (const push of reply.pushes) socket.send(push); }
    catch { this.disconnected(); return; }
    const status = reply.pending || this.newest > this.seen ? 'sending' : 'live';
    if (this.status !== status || notice) {
      this.status = status;
      this.notify(notice);
    }
  }

  changed(version: number) {
    if (this.closed || this.status === 'stopped' || version <= this.seen) return;
    this.newest = Math.max(version, this.newest);
    if (this.status === 'live') { this.status = 'sending'; this.notify(); }
    this.schedule();
  }

  private schedule() {
    if (this.closed || this.scheduled || this.gesture || this.status === 'stopped') return;
    this.scheduled = true;
    void this.serial(async () => {
      this.scheduled = false;
      if (this.connection?.frames.length || this.newest > this.seen || this.status === 'sending') await this.exchange();
    });
  }

  async exchange() {
    if (this.closed || this.status === 'stopped') return;
    const frames = this.connection?.frames;
    const batch = frames?.splice(0, 64) ?? [];
    try {
      const reply = await this.engine.call('room_exchange', [this.record.scope, this.client, batch]);
      if (reply.deferred) {
        frames?.unshift(...batch);
        if (this.status === 'live') { this.status = 'sending'; this.notify(); }
        this.gesture ??= setTimeout(() => { this.gesture = undefined; this.schedule(); }, 40);
        return;
      }
      clearTimeout(this.gesture);
      this.gesture = undefined;
      await this.commit(reply);
      if (frames?.length || this.newest > this.seen) this.schedule();
    } catch { this.stop(); }
  }

  private disconnected() {
    if (this.closed || this.status === 'stopped') return;
    const current = this.connection;
    this.connection = undefined;
    current?.presence.close();
    current?.socket.close();
    if (this.status !== 'offline') {
      this.status = 'offline';
      this.notify('Offline. Edits queue locally and sync when the connection returns.');
    }
    if (this.retry || this.candidate) return;
    this.retry = setTimeout(() => {
      this.retry = undefined;
      void this.connect().catch(() => this.disconnected());
    }, this.delay);
    this.delay = Math.min(30000, this.delay * 2);
  }

  private stop() {
    if (this.closed || this.status === 'stopped') return;
    this.status = 'stopped';
    this.connection?.presence.close();
    this.connection?.socket.close();
    this.candidate?.close();
    clearTimeout(this.retry);
    this.notify('Sync stopped. Duplicate this document to keep unsent edits before reopening the room.');
  }

  get synced() {
    return this.status === 'live' && this.connection?.socket.readyState === WebSocket.OPEN;
  }

  close() {
    this.closed = true;
    clearTimeout(this.retry);
    clearTimeout(this.gesture);
    this.connection?.presence.close();
    this.connection?.socket.close();
    this.candidate?.close();
    this.release?.();
    this.release = undefined;
  }
}
