// Room presence (mission M1): who else is in a live room, what they have
// selected, where they are looking and where their cursor is. Ephemeral by
// design: it rides the room's websocket beside the sync frames, but never
// reaches the engine, the log, undo, storage or replay. Lost frames are fine;
// a heartbeat re-announces the local state so late joiners catch up, and a
// peer that stops speaking expires.

export type PresenceState = {
  selection: string[];
  view: null | { composition: string; x: number; y: number; zoom: number };
  cursor: null | { x: number; y: number };
};
export type Peer = PresenceState & { client: number };

/** Timers and time, injectable for tests. */
export type PresenceClock = {
  now(): number;
  setTimeout(run: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
};

const realClock: PresenceClock = {
  now: () => Date.now(),
  setTimeout: (run, ms) => setTimeout(run, ms),
  clearTimeout: handle => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/** At most 15 presence frames a second. */
export const PRESENCE_INTERVAL = Math.ceil(1000 / 15);
/** Re-announce this often, so a client that joins later sees everyone. */
export const PRESENCE_HEARTBEAT = 4000;
/** A peer unheard for this long is gone (three missed heartbeats). */
export const PRESENCE_TTL = 12000;
export const SELECTION_LIMIT = 32;
export const ID_LIMIT = 128;
/** Larger incoming frames are dropped unread. */
const FRAME_LIMIT = 16384;

const PRESENCE = '{"type":"presence",';
const LEAVE = '{"type":"leave",';

/** One room connection's view of presence. Frames and sends through a link
 *  that is no longer the current one (a stale socket) do nothing. */
export interface PresenceLink {
  /** A frame from this link's socket. True when it is presence (or a
   *  departure) and so must not go to the engine; it is applied only while
   *  this link is current. */
  receive(frame: unknown): boolean;
  /** This connection ended: forget its peers and stop its timers. */
  close(): void;
}

export class Presence {
  private local: PresenceState | null = null;
  /** The room `local` was set in: the last one attached, open or not. */
  private room: string | null = null;
  private peers = new Map<number, { peer: Peer; key: string; seen: number }>();
  private listeners = new Set<(peers: Peer[]) => void>();
  private snapshot: Peer[] = [];
  private link: PresenceLink | null = null;
  private client = 0;
  private send: ((frame: string) => boolean) | null = null;
  private sent: string | null = null;
  private last = -Infinity;
  private trailing: unknown = null;
  private beat: unknown = null;
  private expiry: unknown = null;

  constructor(private clock: PresenceClock = realClock) {}

  /** Whether a websocket frame is presence; such frames never reach the
   *  engine. The server writes `type` first, so this reads only a prefix and
   *  never parses an opaque sync frame. */
  static frame(data: unknown): boolean {
    return typeof data === 'string' && (data.startsWith(PRESENCE) || data.startsWith(LEAVE));
  }

  /** Set the local state for the current room. Sent at once when connected
   *  and not throttled, otherwise once the interval allows. While the room
   *  reconnects it is kept and announced on rejoin; another room starts
   *  from an empty state. */
  update(state: PresenceState): void {
    this.local = clean(state) ?? { selection: [], view: null, cursor: null };
    this.flush(false);
  }

  /** Called now with the current peers and on every change; returns the
   *  unsubscribe function. */
  subscribe(listener: (peers: Peer[]) => void): () => void {
    this.listeners.add(listener);
    listener(this.snapshot);
    return () => { this.listeners.delete(listener); };
  }

  /** A connection to `room` opened (after `room_open`) as `client`.
   *  Replaces any earlier link, clearing its peers, and announces the local
   *  state: kept when this is the same room reconnecting, emptied (selection
   *  and cursor not carried over) when it is another room or the state was
   *  set before any room. `send` returns false when it dropped the frame
   *  (a backed-up socket); it is retried with the next change or heartbeat. */
  attach(room: string, client: number, send: (frame: string) => boolean): PresenceLink {
    this.detach();
    if (room !== this.room && this.local) this.local = { selection: [], view: null, cursor: null };
    this.room = room;
    const link: PresenceLink = {
      receive: frame => {
        if (!Presence.frame(frame)) return false;
        if (this.link === link) this.receive(frame as string);
        return true;
      },
      close: () => { if (this.link === link) this.detach(); },
    };
    this.link = link;
    this.client = client;
    this.send = send;
    this.flush(false);
    return link;
  }

  private detach() {
    this.link = null;
    this.client = 0;
    this.send = null;
    this.sent = null;
    this.last = -Infinity;
    for (const timer of [this.trailing, this.beat, this.expiry]) if (timer !== null) this.clock.clearTimeout(timer);
    this.trailing = this.beat = this.expiry = null;
    if (this.peers.size) {
      this.peers.clear();
      this.emit();
    }
  }

  /** Send the local state if it changed (or `heartbeat`), within the rate. */
  private flush(heartbeat: boolean) {
    const send = this.send;
    if (!send || !this.local || this.trailing !== null) return;
    const frame = JSON.stringify({ type: 'presence', ...this.local });
    if (!heartbeat && frame === this.sent) return;
    const wait = this.last + PRESENCE_INTERVAL - this.clock.now();
    if (wait > 0) {
      this.trailing = this.clock.setTimeout(() => { this.trailing = null; this.flush(false); }, wait);
      return;
    }
    // Never queued behind sync: a frame the socket drops is simply resent
    // with the next change or heartbeat.
    let delivered = false;
    try { delivered = send(frame); } catch { /* the room notices a dead socket itself */ }
    this.sent = delivered ? frame : null;
    this.last = this.clock.now();
    if (this.beat !== null) this.clock.clearTimeout(this.beat);
    this.beat = this.clock.setTimeout(() => { this.beat = null; this.flush(true); }, PRESENCE_HEARTBEAT);
  }

  private receive(frame: string) {
    if (frame.length > FRAME_LIMIT) return;
    let raw: any;
    try { raw = JSON.parse(frame); } catch { return; }
    if (!raw || typeof raw !== 'object') return;
    const client = raw.client;
    if (!Number.isSafeInteger(client) || client <= 0 || client === this.client) return;
    if (raw.type === 'leave') {
      if (!this.peers.delete(client)) return;
      if (!this.peers.size && this.expiry !== null) { this.clock.clearTimeout(this.expiry); this.expiry = null; }
      this.emit();
      return;
    }
    if (raw.type !== 'presence') return;
    const state = clean(raw);
    if (!state) return;
    const key = JSON.stringify(state);
    const previous = this.peers.get(client);
    this.peers.set(client, { peer: { client, ...state }, key, seen: this.clock.now() });
    if (this.expiry === null) this.expiry = this.clock.setTimeout(() => this.sweep(), PRESENCE_TTL);
    if (previous?.key !== key) this.emit();
  }

  private sweep() {
    this.expiry = null;
    const now = this.clock.now();
    let next = Infinity, changed = false;
    for (const [client, { seen }] of this.peers) {
      const due = seen + PRESENCE_TTL;
      if (due <= now) { this.peers.delete(client); changed = true; }
      else next = Math.min(next, due);
    }
    if (next < Infinity) this.expiry = this.clock.setTimeout(() => this.sweep(), next - now);
    if (changed) this.emit();
  }

  private emit() {
    this.snapshot = [...this.peers.values()].map(entry => entry.peer).sort((a, b) => a.client - b.client);
    for (const listener of this.listeners) {
      try { listener(this.snapshot); } catch (error) { console.error(error); }
    }
  }
}

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const id = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length <= ID_LIMIT;

/** Only the known fields, bounded: at most 32 selected ids of up to 128
 *  characters (longer ids are dropped, not cut), finite coordinates and a
 *  positive zoom. Null when it is not an object. */
function clean(raw: any): PresenceState | null {
  if (!raw || typeof raw !== 'object') return null;
  const selection = Array.isArray(raw.selection) ? [...new Set<string>(raw.selection.slice(0, SELECTION_LIMIT).filter(id))] : [];
  const v = raw.view, c = raw.cursor;
  const view = v && typeof v === 'object' && id(v.composition) && finite(v.x) && finite(v.y) && finite(v.zoom) && v.zoom > 0
    ? { composition: v.composition, x: v.x, y: v.y, zoom: v.zoom } : null;
  const cursor = c && typeof c === 'object' && finite(c.x) && finite(c.y) ? { x: c.x, y: c.y } : null;
  return { selection, view, cursor };
}
