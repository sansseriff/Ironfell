import type { DocumentCommand, EngineRequest } from './protocol.generated';
export interface StateChange {
  version: number; sessionVersion: number; resolvedVersion: number;
  expressions: string[]; nodes: string[]; authored: boolean; structure: boolean; compositions: boolean; narratives: boolean; entities: boolean; reset: boolean;
  /** Something is moving: only the live reads are told. The rest hear at the end (engine/editor.rs, `Unsent`). */
  moving: boolean;
  canUndo: boolean; canRedo: boolean;
}
type Listener = { value: (value: any) => void; error?: (error: unknown) => void; panel?: string };
export type Interest = Omit<Extract<EngineRequest, { ty: 'setUiInterest' }>, 'ty'>;
type Query = {
  command: DocumentCommand; listeners: Set<Listener>; dependencies: Set<string>;
  serialized?: string; value?: unknown; generation: number; dirty: boolean; inFlight: boolean;
};
/** One cached read per active query. Consumers own subscriptions; invalidation
 * uses touched/resolved nodes, not broad authored-version rereads. */
export class QuerySubscriptions {
  private queries = new Map<string, Query>();
  private scheduled = false;
  private active = false;
  private epoch = 0;
  private interest = '';
  /** The watched set may have changed since it was last sent. */
  private stale = false;
  private reads = new Map<string, number>();
  /** The panel the user is working in: its reads follow a drag or playback. */
  private inUse: string | undefined;
  constructor(private request: (command: DocumentCommand) => Promise<string>, private observe: (interest: Interest) => void = () => {}) {}
  start() { this.active = true; this.interest = ''; this.stale = true; this.schedule(); }
  subscribe<T>(command: DocumentCommand, value: (result: T) => void, error?: (error: unknown) => void, panel?: string): () => void {
    const key = JSON.stringify(command);
    let query = this.queries.get(key);
    if (!query) {
      query = { command, listeners: new Set(), dependencies: dependencies(command), generation: 0, dirty: true, inFlight: false };
      this.queries.set(key, query);
    }
    const listener = { value, error, panel };
    query.listeners.add(listener);
    if (query.serialized !== undefined) value(query.value as T);
    this.stale = true;
    this.schedule();
    const captured = query;
    return () => {
      captured.listeners.delete(listener);
      if (!captured.listeners.size && this.queries.get(key) === captured) {
        captured.generation++; this.queries.delete(key); this.stale = true; this.schedule();
      }
    };
  }
  use(panel: string | undefined) {
    if (panel === this.inUse) return;
    this.inUse = panel; this.stale = true;
    // It may have been held for a while.
    for (const query of this.queries.values()) if (panel && this.live(query)) { query.dirty = true; query.generation++; }
    this.schedule();
  }
  /** Agents' waits are always answered: nobody looks at them. */
  private live(query: Query) {
    if (query.command.op === 'settled' || query.command.op === 'settled_page') return true;
    return this.inUse !== undefined && [...query.listeners].some(l => l.panel === this.inUse);
  }
  /** An apply reply can precede the frame with its touched nodes. Retire
   * readiness answers immediately, leaving UI invalidation to the frame. */
  applied() {
    for (const query of this.queries.values()) {
      if (query.command.op !== 'settled' && query.command.op !== 'settled_page') continue;
      query.serialized = undefined;
      query.value = undefined;
      query.dirty = true;
      query.generation++;
    }
    this.schedule();
  }
  invalidate(change: StateChange) {
    for (const query of this.queries.values()) {
      if (change.moving && !this.live(query)) continue;
      const op = query.command.op;
      const relevant = change.reset || (() => {
        switch (query.command.op) {
          case 'narrative_value': return change.expressions.includes(query.command.expression);
          case 'narrative_read': return change.authored && (!query.dependencies.size || change.nodes.some(id => query.dependencies.has(id)));
          case 'narrative_list': return change.narratives;
          case 'entities': return change.entities;
          case 'compositions':
          case 'composition_info': return change.compositions;
          case 'workspace_strip': return change.authored;
          default: return wholeDocument(query.command) ? change.authored || change.structure : change.structure || !query.dependencies.size || change.nodes.some(node => query.dependencies.has(node));
        }
      })();
      // A new subscriber must not synchronously consume the previous
      // revision's cached answer while the replacement read is in flight.
      if (relevant) {
        if (change.reset || op === 'settled' || op === 'settled_page' || op === 'narrative_value') {
          query.serialized = undefined;
          query.value = undefined;
        }
        query.dirty = true;
        query.generation++;
      }
    }
    this.schedule();
  }
  stats() { return { active: this.queries.size, reads: Object.fromEntries(this.reads) }; }
  dispose() {
    this.active = false; this.epoch++;
    for (const query of this.queries.values()) query.generation++;
    this.queries.clear();
  }
  /** Sent once per batch, ahead of the batch's reads: a component mounting
   * hundreds of queries posts one list, and nothing it reads goes unwatched. */
  private publishInterests() {
    if (!this.stale) return;
    this.stale = false;
    let all = false, compositions = false;
    const nodes = new Set<string>();
    const expressions: string[] = [];
    const live: Interest['live'] = { all: false, expressions: false, nodes: [] };
    const liveNodes = new Set<string>();
    for (const query of this.queries.values()) {
      const follows = this.live(query);
      if (query.command.op === 'narrative_value') {
        expressions.push(query.command.expression);
        live.expressions ||= follows;
        continue;
      }
      if (query.command.op === 'narrative_read') continue;
      if (query.command.op === 'compositions' || query.command.op === 'composition_info') compositions = true;
      else if (listQuery(query.command)) continue;
      else if (!query.dependencies.size) { all = true; live.all ||= follows; }
      for (const node of query.dependencies) { nodes.add(node); if (follows) liveNodes.add(node); }
    }
    live.nodes = [...liveNodes].sort();
    const interest = { all, compositions, expressions: expressions.sort(), nodes: [...nodes].sort(), live };
    const serialized = JSON.stringify(interest);
    if (serialized !== this.interest) { this.interest = serialized; this.observe(interest); }
  }
  private schedule() {
    if (this.scheduled || !this.active) return;
    this.scheduled = true;
    queueMicrotask(() => {
      this.scheduled = false;
      if (!this.active) return;
      this.publishInterests();
      for (const [key, query] of this.queries) if (query.dirty && !query.inFlight) void this.refresh(key, query);
    });
  }
  private async refresh(key: string, query: Query) {
    query.inFlight = true; query.dirty = false;
    const generation = query.generation, epoch = this.epoch;
    const current = () => this.active && epoch === this.epoch && this.queries.get(key) === query && query.generation === generation;
    try {
      this.reads.set(key, (this.reads.get(key) ?? 0) + 1);
      if (this.reads.size > 512) this.reads.delete(this.reads.keys().next().value!);
      const serialized = await this.request(query.command);
      if (!current()) return;
      if (query.serialized !== serialized) {
        const value = query.command.op === 'view' ? serialized : JSON.parse(serialized);
        query.serialized = serialized; query.value = value;
        if (query.command.op === 'narrative_read') {
          // Blocks, their ordering parent, labels, and what the steps speak of. Live atoms subscribe separately.
          const ids = new Set<string>();
          if (value.ok) {
            ids.add(value.id);
            for (const id of value.reads) ids.add(id);
            for (const block of value.blocks) {
              ids.add(block.id);
              for (const mark of block.marks) if (mark.type === 'mention' && mark.target) ids.add(mark.target);
            }
          }
          query.dependencies = ids;
        } else if (!listQuery(query.command) && !wholeDocument(query.command) && query.command.op !== 'narrative_value') {
          query.dependencies = new Set([...dependencies(query.command), ...references(serialized)]);
        }
        this.stale = true;
        this.schedule();
        for (const listener of query.listeners) listener.value(value);
      }
    } catch (error) {
      if (current()) for (const listener of query.listeners) listener.error?.(error);
    } finally {
      query.inFlight = false;
      if (query.dirty && this.queries.get(key) === query) this.schedule();
    }
  }
}
function references(text: string): Set<string> {
  return new Set(text.match(/#[A-Za-z0-9_]+(?:\/[A-Za-z0-9_~-]+)*/g) ?? []);
}
function dependencies(command: DocumentCommand): Set<string> {
  if ('node' in command) return new Set([command.node]);
  if ('nodes' in command) return new Set(command.nodes);
  if (command.op === 'view') {
    const scope = JSON.parse(command.query_json).scope;
    return typeof scope === 'string' && scope.startsWith('#') ? new Set([scope]) : new Set();
  }
  return new Set();
}

function wholeDocument(command: DocumentCommand): boolean {
  return command.op === 'view' && JSON.parse(command.query_json).scope == null;
}

// These lists have their own invalidation. Their entire JSON response must
// never become a list of node subscriptions.
function listQuery(command: DocumentCommand) {
  return ['workspace_strip', 'narrative_list', 'entities', 'compositions', 'composition_info'].includes(command.op);
}
