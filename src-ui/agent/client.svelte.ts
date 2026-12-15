/**
 * The panel's view of the agent host (src-agent/): one WebSocket for the
 * window, holding every thread the host owns. The host decides; this mirrors
 * what it sends and forwards what the person does. Native asks Tauri for the
 * host's address and token (`agent_host`); a loopback dev page pairs with a
 * host started by `bun run agent:dev`.
 */
import { isNativeHost } from '../runtime/native_host';
import { AGENT_PROTOCOL, type ClientMessage, type HostMessage, type Item, type PermissionMode, type ProviderStatus, type RequestResponse, type ThreadSnapshot } from './protocol';

const DEV_HOST = 'http://127.0.0.1:4319';
const LAST_THREAD = 'iron.agent.thread';

export type ConnectionState = { status: 'connecting' } | { status: 'connected' } | { status: 'unavailable'; reason: string };

async function discover(): Promise<{ endpoint: string; token: string }> {
  if (isNativeHost()) return await (window as any).__TAURI__.core.invoke('agent_host');
  if (!/^(localhost|127\.0\.0\.1)$/.test(location.hostname)) throw new Error('Agents run in the Iron desktop app.');
  const response = await fetch(`${DEV_HOST}/pair`, { method: 'POST' }).catch(() => null);
  if (!response?.ok) throw new Error('Start the agent host with `bun run agent:dev`, or use the Iron desktop app.');
  return { endpoint: `${DEV_HOST.replace('http', 'ws')}/ws`, token: (await response.json()).token };
}

export class AgentClient {
  connection: ConnectionState = $state({ status: 'connecting' });
  threads: ThreadSnapshot[] = $state([]);
  providers: ProviderStatus[] = $state([]);
  home = $state('');
  currentId = $state('');
  lastError = $state('');
  private socket: WebSocket | null = null;
  private retry = 0;

  constructor() {
    try { this.currentId = localStorage.getItem(LAST_THREAD) ?? ''; } catch { /* storage may be blocked */ }
    void this.connect();
  }

  get current(): ThreadSnapshot | undefined {
    return this.threads.find(t => t.thread.id === this.currentId);
  }

  /** Threads, most recently active first. */
  get listed(): ThreadSnapshot[] {
    return [...this.threads].sort((a, b) => b.thread.updatedAt - a.thread.updatedAt);
  }

  private async connect() {
    this.connection = { status: 'connecting' };
    let target: { endpoint: string; token: string };
    try { target = await discover(); }
    catch (error) { this.connection = { status: 'unavailable', reason: error instanceof Error ? error.message : String(error) }; return; }
    const socket = new WebSocket(target.endpoint, [AGENT_PROTOCOL, target.token]);
    this.socket = socket;
    socket.onopen = () => { this.retry = 0; this.connection = { status: 'connected' }; };
    socket.onmessage = event => this.receive(JSON.parse(String(event.data)) as HostMessage);
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      this.connection = { status: 'unavailable', reason: 'Lost the connection to the agent host. Reconnecting…' };
      // The host outlives page reloads; it may be restarting.
      setTimeout(() => void this.connect(), Math.min(10_000, 500 * 2 ** this.retry++));
    };
  }

  private snapshot(id: string) { return this.threads.find(t => t.thread.id === id); }

  private receive(message: HostMessage) {
    switch (message.type) {
      case 'hello':
        this.threads = message.threads;
        this.providers = message.providers;
        this.home = message.home;
        if (!this.current) this.currentId = this.listed[0]?.thread.id ?? '';
        return;
      case 'thread': {
        const found = this.snapshot(message.thread.id);
        if (found) found.thread = message.thread;
        else this.threads.push({ thread: message.thread, turns: [], items: [] });
        return;
      }
      case 'turn': {
        const found = this.snapshot(message.threadId);
        if (!found) return;
        const index = found.turns.findIndex(t => t.id === message.turn.id);
        if (index >= 0) found.turns[index] = message.turn; else found.turns.push(message.turn);
        return;
      }
      case 'item': {
        const found = this.snapshot(message.threadId);
        if (!found) return;
        const index = found.items.findIndex(i => i.id === message.item.id);
        if (index >= 0) found.items[index] = message.item; else found.items.push(message.item);
        return;
      }
      case 'delta': {
        const item = this.snapshot(message.threadId)?.items.find(i => i.id === message.itemId);
        if (item && (item.kind === 'assistant' || item.kind === 'reasoning')) item.text += message.text;
        return;
      }
      case 'deleted':
        this.threads = this.threads.filter(t => t.thread.id !== message.threadId);
        if (this.currentId === message.threadId) this.open(this.listed[0]?.thread.id ?? '');
        return;
      case 'error':
        this.lastError = message.error;
        return;
    }
  }

  private post(message: ClientMessage) {
    if (this.socket?.readyState !== WebSocket.OPEN) { this.lastError = 'The agent host is not connected.'; return; }
    this.lastError = '';
    this.socket.send(JSON.stringify(message));
  }

  open(id: string) {
    this.currentId = id;
    try { localStorage.setItem(LAST_THREAD, id); } catch { /* storage may be blocked */ }
  }

  /** A new thread with the last one's folder and mode (full access first). */
  create(): string {
    const id = crypto.randomUUID();
    const prior = this.current?.thread;
    this.post({ type: 'create', thread: { id, provider: 'claude', cwd: prior?.cwd ?? this.home, mode: prior?.mode ?? 'full-access', model: prior?.model } });
    this.open(id);
    return id;
  }

  send(text: string) {
    const id = this.current ? this.currentId : this.create();
    this.post({ type: 'send', threadId: id, text });
  }

  interrupt() { if (this.currentId) this.post({ type: 'interrupt', threadId: this.currentId }); }
  respond(requestId: string, response: RequestResponse) { this.post({ type: 'respond', threadId: this.currentId, requestId, response }); }
  configure(change: { mode?: PermissionMode; cwd?: string; model?: string }) { if (this.currentId) this.post({ type: 'configure', threadId: this.currentId, ...change }); }
  remove(id: string) { this.post({ type: 'delete', threadId: id }); }

  running(snapshot = this.current): boolean {
    return !!snapshot?.turns.some(turn => turn.status === 'running');
  }
}

let client: AgentClient | null = null;
/** The window's one client, made when an agent panel first shows. */
export function agentClient(): AgentClient {
  return client ??= new AgentClient();
}

export type { Item };
